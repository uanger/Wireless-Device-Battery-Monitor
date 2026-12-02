//! EWEADN A5 Ultra tri-mode mouse, 2.4 GHz receiver VID 258A PID 0138.
//!
//! This receiver is **not** the stock SinoWealth 002F one: a 15 s `--listen` capture
//! showed that its `FF00:0001 0/0/8` feature collection answers `#5` with UTF-16 text
//! (`75 00 73 00 65 00 6F 00`), not the `05 80 01` link reply the SinoWealth read
//! expects. Direct `hid.dll` probes (`05 80`, `05 90`, `05 81`, ...) got no response,
//! and `HidD_GetInputReport` could not read report id 9 back either. The level can
//! only be observed on the `FF02:0002` collection (8-byte input, 520-byte feature):
//!
//!   push   09 0A 05 2E 00 00 00 00      0x2E = 46 (%)
//!           ^^ ^^ ^^ ^^
//!           report id, head, level, then zeros
//!
//! The shape matches the passive status push documented for the same brand's X23 Pro
//! (eweadn-battery-tray, MIT, github.com/17iii/eweadn-battery-tray), only with a
//! different report id and an 8-byte instead of a 32-byte report.
//!
//! The frames are **event driven**, not periodic: a 15 s listen caught one frame while
//! the mouse was awake, but 60 s and 90 s unattended `--probe` runs caught none. A5
//! Ultra also enumerates as `258A:0136` "EWEADN A5Ultra" when the USB cable is used;
//! in wired mode the mouse is bus powered, the receiver is idle and no status frame is
//! ever emitted. The driver therefore keeps a long-lived read-only listener instead of
//! waiting inside a poll: a synchronous 40 s wait used to hold the polling flag and made
//! the whole tray unresponsive. `poll` only reads the cached value and returns at once.
//!
//! Strictly read-only: the driver opens the input collection for reading and never sends
//! any report to the receiver.
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VID: u16 = 0x258A;
const PID: u16 = 0x0138;
/// A reading older than this is dropped (receiver unplugged or mouse back on cable).
const MAX_AGE_MS: u64 = 300_000;
/// One overlapped read timeout. Short enough that a detached thread costs nothing.
const READ_MS: u32 = 2_000;

static LEVEL: AtomicI32 = AtomicI32::new(-1);
static STAMP_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Battery percentage from one 8-byte status input report (report id included).
pub fn parse(r: &[u8]) -> Option<i32> {
    if r.len() < 4 || r[0] != 0x09 || r[1] != 0x0A || r[2] != 0x05 || r[3] > 100 {
        return None;
    }
    Some(i32::from(r[3]))
}

/// Detached listener: keeps the input collection open and caches the last status frame.
/// Reopens periodically so a receiver that was unplugged and plugged back in is picked up.
fn listen(c: HidColl) {
    loop {
        let Some(d) = HidDev::open_read_only(&c) else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        let mut quiet = 0u32;
        loop {
            let Some(r) = d.read(READ_MS) else {
                quiet += 1;
                // About 10 s of silence: drop the handle and check the device again.
                if quiet >= 5 {
                    break;
                }
                continue;
            };
            quiet = 0;
            if let Some(level) = parse(&r) {
                LEVEL.store(level, Ordering::Relaxed);
                STAMP_MS.store(now_ms(), Ordering::Relaxed);
            }
        }
    }
}

fn start_listener(c: &HidColl) {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let c = c.clone();
    let spawned = std::thread::Builder::new()
        .name("eweadn-a5".into())
        .spawn(move || listen(c))
        .is_ok();
    if !spawned {
        STARTED.store(false, Ordering::Relaxed);
    }
}

pub fn poll(ctx: &mut PollContext) {
    if ctx.is_claimed(VID, PID) {
        return;
    }
    let colls = ctx.find(VID, PID, |c| c.page() == 0xFF02 && c.usage() == 0x0002 && c.in_len() == 8);
    if let Some(c) = colls.first() {
        start_listener(c);
    }
    let level = LEVEL.load(Ordering::Relaxed);
    let stamp = STAMP_MS.load(Ordering::Relaxed);
    if level < 0 || stamp == 0 || now_ms().saturating_sub(stamp) > MAX_AGE_MS {
        return;
    }
    let s = DeviceStatus {
        key: "eweadn:a5-ultra".into(),
        name: "EWEADN A5 Ultra".into(),
        kind: DeviceKind::Mouse,
        via: "2.4 GHz receiver".into(),
        hw: Some((VID, PID)),
        grace_sec: 1800,
        percent: level,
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
