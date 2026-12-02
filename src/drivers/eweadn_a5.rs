//! EWEADN A5 Ultra tri-mode mouse on its SinoWealth 2.4 GHz receiver, VID 258A PID 0138.
//!
//! This receiver is **not** the stock SinoWealth 002F one: a 15 s `--listen` capture
//! showed that its `FF00:0001 0/0/8` feature collection answers `#5` with UTF-16 text
//! (`75 00 73 00 65 00 6F 00`), not the `05 80 01` link reply the SinoWealth read
//! expects. The `05 80` / `05 90` query therefore never registers a device.
//!
//! What does carry the level is the `FF02:0002` collection (8-byte input, 520-byte
//! feature): the receiver pushes a short status frame about every 10 s while the mouse
//! is awake. Captured on this exact unit:
//!
//!   push   09 0A 05 2E 00 00 00 00      0x2E = 46 (%)
//!           ^^ ^^ ^^ ^^
//!           report id, head, level, then zeros
//!
//! The shape matches the passive status push documented for the same brand's X23 Pro
//! (eweadn-battery-tray, MIT, github.com/17iii/eweadn-battery-tray: a fixed 3-byte
//! head followed by the level, no charging flag), only with a different report id and
//! an 8-byte instead of a 32-byte report.
//!
//! Strictly read-only: the driver only opens the input collection for reading and
//! never sends any report to the receiver.
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use crate::util::Deadline;

const VID: u16 = 0x258A;
const PID: u16 = 0x0138;
/// Frames arrive roughly every 10 s; allow several chances before giving up.
const WAIT_MS: u64 = 40_000;

/// Battery percentage from one 8-byte status input report (report id included).
pub fn parse(r: &[u8]) -> Option<i32> {
    if r.len() < 4 || r[0] != 0x09 || r[1] != 0x0A || r[2] != 0x05 || r[3] > 100 {
        return None;
    }
    Some(i32::from(r[3]))
}

fn read_level(c: &HidColl) -> Option<i32> {
    let d = HidDev::open_read_only(c)?;
    let end = Deadline::in_ms(WAIT_MS);
    loop {
        let left = end.left_ms();
        if left == 0 {
            return None;
        }
        let Some(r) = d.read(left) else { continue };
        if let Some(level) = parse(&r) {
            return Some(level);
        }
    }
}

pub fn poll(ctx: &mut PollContext) {
    if ctx.is_claimed(VID, PID) {
        return;
    }
    let colls = ctx.find(VID, PID, |c| c.page() == 0xFF02 && c.usage() == 0x0002 && c.in_len() == 8);
    let Some(percent) = colls.iter().find_map(read_level) else { return };
    let s = DeviceStatus {
        key: "eweadn:a5-ultra".into(),
        name: "EWEADN A5 Ultra".into(),
        kind: DeviceKind::Mouse,
        via: "2.4 GHz receiver".into(),
        hw: Some((VID, PID)),
        grace_sec: 1800,
        percent,
        ..Default::default()
    };
    ctx.add(s, VID, PID);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_frame() {
        assert_eq!(parse(&[0x09, 0x0A, 0x05, 0x2E, 0, 0, 0, 0]), Some(46));
        assert_eq!(parse(&[0x09, 0x0A, 0x05, 100, 0, 0, 0, 0]), Some(100));
    }

    #[test]
    fn rejects_other_frames() {
        assert_eq!(parse(&[0x09, 0x0A, 0x05, 101, 0, 0, 0, 0]), None);
        assert_eq!(parse(&[0x09, 0x0A, 0x04, 46, 0, 0, 0, 0]), None);
        assert_eq!(parse(&[0x08, 0x0A, 0x05, 46, 0, 0, 0, 0]), None);
        assert_eq!(parse(&[0x09, 0x0A]), None);
    }
}
