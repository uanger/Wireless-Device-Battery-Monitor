//! AJAZZ AJ159 NL P on its NearLink (星闪) 2.4 GHz receiver, VID 7768 PID 6425.
//!
//! Protocol from the open reverse-engineering of this exact mouse
//! (alfaisaldev/AJ159-NL-P-web-based-driver-micetil, AGPL-3.0, verified on hardware):
//! the vendor collection `FFB2:0001` carries 64-byte reports with report id 6.
//! Two read-only ways to get the level, neither of which writes any setting:
//!
//!   query   06 05 01 00 00 00 ...            (class 0x05 info read, as the vendor app sends)
//!   reply   06 05 24 00 00 01 00 .. 64 ..   level at byte 13 (value[7])
//!
//!   push    06 FA 03 00 00 03 64 01         (unsolicited, ~30 s while awake)
//!                          ^^ ^^            tag 0x03, percent, charge state
//!
//! The receiver always relays charge state 1, so the charging flag is deliberately
//! ignored: only the percentage is shown. On Windows the query is tried first; if
//! the receiver does not answer it, we listen for the next push instead.
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use crate::util::Deadline;

const VID: u16 = 0x7768;
const PID: u16 = 0x6425;
const REQUEST: [u8; 6] = [0x06, 0x05, 0x01, 0x00, 0x00, 0x00];
const INFO_PERCENT: usize = 13;
/// The receiver pushes a status frame about every 30 s while the mouse is awake.
const WAIT_MS: u64 = 35000;

/// Battery percentage from either a class-0x05 query reply or a 0xFA push frame.
pub fn parse(r: &[u8]) -> Option<i32> {
    if r.len() < 8 || r[0] != 0x06 {
        return None;
    }
    match r[1] {
        0x05 if r.len() > INFO_PERCENT && r[INFO_PERCENT] <= 100 => Some(i32::from(r[INFO_PERCENT])),
        0xFA if r.len() > 7 && r[5] == 0x03 && r[6] <= 100 => Some(i32::from(r[6])),
        _ => None,
    }
}

fn read_level(c: &HidColl) -> Option<i32> {
    // 1) The class-0x05 read the vendor's own driver performs on every start.
    if let Some(d) = HidDev::open(c) {
        if let Some(r) = d.set_output_and_read(&REQUEST, 700) {
            if let Some(level) = parse(&r) {
                return Some(level);
            }
        }
    }
    // 2) Fall back to passively listening for the receiver's status push.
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
    let colls = ctx.find(VID, PID, |c| {
        c.page() == 0xFFB2 && c.usage() == 0x0001 && c.in_len() == 64 && c.out_len() == 64
    });
    let Some(percent) = colls.iter().find_map(read_level) else { return };
    let s = DeviceStatus {
        key: "ajazz:aj159-nlp".into(),
        name: "AJAZZ AJ159 NLP".into(),
        kind: DeviceKind::Mouse,
        via: "NearLink receiver".into(),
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
    fn info_reply() {
        let mut r = vec![0u8; 64];
        r[..14].copy_from_slice(&[0x06, 0x05, 0x24, 0, 0, 0x01, 0, 0x25, 0x6d, 0x12, 0x10, 0x01, 0x01, 0x64]);
        assert_eq!(parse(&r), Some(100));
        r[13] = 58;
        assert_eq!(parse(&r), Some(58));
    }

    #[test]
    fn push_frame() {
        let mut r = vec![0u8; 64];
        r[..8].copy_from_slice(&[0x06, 0xFA, 0x03, 0, 0, 0x03, 0x3A, 0x01]);
        assert_eq!(parse(&r), Some(58));
    }

    #[test]
    fn rejects_other_frames() {
        assert_eq!(parse(&[0x06, 0x05]), None);
        let mut r = vec![0u8; 64];
        r[0] = 0x06;
        r[1] = 0x05;
        r[13] = 101;
        assert_eq!(parse(&r), None);
        r[1] = 0xFA;
        r[5] = 0x02;
        assert_eq!(parse(&r), None);
        r[0] = 0x07;
        assert_eq!(parse(&r), None);
    }
}
