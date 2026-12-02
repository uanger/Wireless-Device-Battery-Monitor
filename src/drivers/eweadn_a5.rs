//! EWEADN A5 Ultra tri-mode mouse, 2.4 GHz receiver VID 258A PID 0138.
//!
//! This receiver is **not** the stock SinoWealth 002F one: its `FF00:0001 0/0/8`
//! feature collection answers `#5` with UTF-16 text and ignores `05 80` / `05 90`.
//! The level lives on the `FF02:0002` collection (8-byte input, 520-byte feature)
//! in two independent, read-only forms:
//!
//! 1. Unsolicited 8-byte input reports (report id 9), event driven:
//!
//!      push   09 0A 05 2E 00 00 00 00      0x2E = 46 (%)
//!
//!    Same "fixed head + level" shape as the passive push documented for the
//!    EWEADN X23 Pro (17iii/eweadn-battery-tray, MIT), with a different id/length.
//!
//! 2. A 520-byte feature report (report id 9) that the receiver keeps updated.
//!    `HidD_GetFeature(9)` returns it with no write at all:
//!
//!      get    09 0C 09 01 01 00 01 00 46 00 00 ...
//!                                      ^^ byte 8 = 0x46 = 70 (%)
//!
//!    Earlier probes only tried report ids 0..8, which is why this was missed.
//!    **Cross-check**: at the same moment BatteryHub's push listener recorded
//!    `0x46` = 70 in History.bin, and the sequence 74 -> 73 -> 71 -> 70 behaves
//!    like a discharging battery. Two independent paths agree, so byte 8 / r[3]
//!    really is the battery percentage, not mouse motion data.
//!
//! The mouse enumerates as `258A:0136` "EWEADN A5Ultra" when the USB cable is
//! used (confirmed by the vendor's own `Dev/ms/A5Ultra/MS.ini`: PID=0x0136,
//! PID_Wireless=0x0138). In wired mode it is bus powered, the receiver is idle
//! and no battery state is emitted - 60 s / 90 s captures produced zero frames.
//!
//! `poll` does a fast read-only feature query first and falls back to a cached
//! value from one detached listener thread. An earlier version waited 40 s inside
//! `poll` and held the polling flag, making the tray unresponsive in wired mode.
//!
//! Strictly read-only: no SetFeature / write report is ever sent to the receiver.
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VID: u16 = 0x258A;
const PID: u16 = 0x0138;
/// A reading older than this is dropped (receiver unplugged or mouse back on cable).
const MAX_AGE_MS: u64 = 300_000;
/// One overlapped read timeout for the detached push listener.
const READ_MS: u32 = 2_000;
/// Report id of the 520-byte feature status block.
const STATUS_REPORT_ID: u8 = 0x09;

static LEVEL: AtomicI32 = AtomicI32::new(-1);
static STAMP_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Battery percentage from one 8-byte unsolicited status input report.
pub fn parse(r: &[u8]) -> Option<i32> {
    if r.len() < 4 || r[0] != 0x09 || r[1] != 0x0A || r[2] != 0x05 || r[3] > 100 {
        return None;
    }
    Some(i32::from(r[3]))
}

/// Battery percentage from the 520-byte feature status block (report id 9).
/// The first three bytes tag the "device status" reply; byte 8 is the level.
/// Requiring the `09 0C 09` tag keeps a buffer left over from another command
/// (e.g. `09 0A 05 ... 04 ...`, where byte 8 is 4) from being read as 4%.
pub fn parse_status(r: &[u8]) -> Option<i32> {
    if r.len() < 9 || r[0] != 0x09 || r[1] != 0x0C || r[2] != 0x09 || r[8] > 100 {
        return None;
    }
    Some(i32::from(r[8]))
}

/// Pure read-only query: no SetFeature, no write report.
fn query_level(c: &HidColl) -> Option<i32> {
    let d = HidDev::open(c)?;
    let r = d.get_feature(STATUS_REPORT_ID)?;
    parse_status(&r)
}

/// Detached listener: keeps the input collection open and caches push frames.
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

fn cache(level: i32) {
    LEVEL.store(level, Ordering::Relaxed);
    STAMP_MS.store(now_ms(), Ordering::Relaxed);
}

pub fn poll(ctx: &mut PollContext) {
    if ctx.is_claimed(VID, PID) {
        return;
    }
    let colls = ctx.find(VID, PID, |c| c.page() == 0xFF02 && c.usage() == 0x0002 && c.in_len() == 8);
    if let Some(c) = colls.first() {
        start_listener(c);
        // Preferred path: a fast, purely read-only status query. Works even when
        // no event frame is pushed (or another app is holding the input pipe).
        if let Some(level) = query_level(c) {
            cache(level);
        }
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

    #[test]
    fn feature_status_block() {
        let mut r = vec![0u8; 520];
        r[..9].copy_from_slice(&[0x09, 0x0C, 0x09, 0x01, 0x01, 0x00, 0x01, 0x00, 0x46]);
        assert_eq!(parse_status(&r), Some(70));
        // A buffer left over from the 09 0A 05 command must not be read as 4%.
        let mut other = vec![0u8; 520];
        other[..9].copy_from_slice(&[0x09, 0x0A, 0x05, 0, 0, 0, 0, 0, 0x04]);
        assert_eq!(parse_status(&other), None);
        assert_eq!(parse_status(&[0x09, 0x0C, 0x09, 0, 0, 0, 0, 0]), None);
    }
}
