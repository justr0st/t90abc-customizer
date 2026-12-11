//! USB bootloader protocol (HID, 64-byte reports), as implemented by the open-source atk-flash tool.
//! Transport-agnostic: the app plugs in hidapi, the tests a simulated bootloader.
use crate::atk::{parse_atk, HDR};
use crate::Error;
use std::time::{Duration, Instant};

pub const USB_VID: u16 = 0x19F5;
pub const USB_PID: u16 = 0x3245;

pub mod fn_code {
    pub const INFO: u8 = 0x10;
    pub const FWINFO: u8 = 0x11;
    pub const START: u8 = 0x12;
    pub const DATA: u8 = 0x13;
    pub const END: u8 = 0x14;
    pub const BOOT: u8 = 0x15;
}
use fn_code::*;

/// A HID connection to the bootloader.
pub trait FlashIo {
    fn send(&mut self, frame: &[u8; 64]) -> Result<(), Error>;
    /// One input report, or `None` after `timeout`.
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, Error>;
    /// Drops any queued input reports.
    fn drain(&mut self);
}

/// `[0xAF, fn, seq, len, data…, chk]`; all frame bytes sum to 0 mod 256.
pub fn build_frame(func: u8, seq: u8, data: &[u8]) -> [u8; 64] {
    let mut f = [0u8; 64];
    let n = data.len();
    f[0] = 0xAF;
    f[1] = func;
    f[2] = seq;
    f[3] = n as u8;
    f[4..4 + n].copy_from_slice(data);
    let s = f[..4 + n].iter().fold(0u8, |a, &b| a.wrapping_add(b));
    f[4 + n] = 0u8.wrapping_sub(s);
    f
}

pub fn frame_ok(r: &[u8]) -> bool {
    if r.len() < 6 {
        return false;
    }
    let n = r[3] as usize;
    if 5 + n > r.len() {
        return false;
    }
    r[..5 + n].iter().fold(0u8, |a, &b| a.wrapping_add(b)) == 0
}

fn exchange(
    io: &mut dyn FlashIo,
    func: u8,
    seq: u8,
    data: &[u8],
    timeout_ms: u64,
) -> Result<Option<Vec<u8>>, Error> {
    io.drain();
    io.send(&build_frame(func, seq, data))?;
    let until = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let now = Instant::now();
        if now >= until {
            return Ok(None);
        }
        let Some(r) = io.recv(until - now)? else {
            return Ok(None);
        };
        if !frame_ok(&r) || r[0] != 0xDF || r[1] != func {
            continue; // unrelated frame
        }
        if func != INFO && r[3] >= 1 && r[4] == 2 {
            continue; // "task running": keep waiting
        }
        return Ok(Some(r));
    }
}

/// Whether the iron confirmed the final BOOT step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashResult {
    Confirmed,
    Unconfirmed,
}

/// Checks that an .atk looks like T90 application firmware before anything is sent.
pub fn check_image(atk: &[u8]) -> Result<(), Error> {
    let payload = parse_atk(atk)?.payload;
    if payload.len() < 1024 {
        return Err(Error::new("Image is too small."));
    }
    let sp = u32::from_le_bytes(payload[0..4].try_into().unwrap());
    let rv = u32::from_le_bytes(payload[4..8].try_into().unwrap());
    if !(0x2000_0000..=0x2000_6000).contains(&sp) || !(0x0800_5000..0x0801_F000).contains(&rv) {
        return Err(Error::new(
            "Image does not look like T90 application firmware (bad vector table).",
        ));
    }
    Ok(())
}

pub fn flash_atk(
    io: &mut dyn FlashIo,
    atk: &[u8],
    progress: &mut dyn FnMut(f64),
    log: &mut dyn FnMut(&str),
) -> Result<FlashResult, Error> {
    check_image(atk)?;
    let ok =
        |r: &Option<Vec<u8>>, f: u8| matches!(r, Some(r) if r[1] == f && r[3] >= 1 && r[4] == 0);
    let res = |r: &Option<Vec<u8>>| match r {
        Some(r) if r[3] >= 1 => format!("0x{:02x}", r[4]),
        _ => "no reply".into(),
    };
    let rejected = |r: &Option<Vec<u8>>| matches!(r, Some(r) if r[3] >= 1 && r[4] != 0);

    let r = exchange(io, INFO, 0, &[], 1500)?;
    if r.is_none() {
        return Err(Error::new(
            "The iron did not answer. Is it in update mode? Nothing was written.",
        ));
    }
    log("Bootloader answered.");
    let r = exchange(io, FWINFO, 0, &atk[..HDR], 1000)?;
    if !ok(&r, FWINFO) {
        return Err(Error(format!(
            "Iron refused the firmware header ({}). Nothing was written.",
            res(&r)
        )));
    }
    let r = exchange(io, START, 0, &[], 8000)?;
    if !ok(&r, START) {
        return Err(Error(format!(
            "Iron refused to start the update ({}). Nothing was written.",
            res(&r)
        )));
    }
    log("Erased, writing…");
    let chunk = if (1..=58).contains(&atk[5]) {
        atk[5] as usize
    } else {
        32
    };
    let (mut off, mut seq) = (HDR, 0u8);
    let total = (atk.len() - HDR) as f64;
    while off < atk.len() {
        let piece = &atk[off..(off + chunk).min(atk.len())];
        let mut tries = 0;
        let r = loop {
            let r = exchange(io, DATA, seq, piece, 1000)?;
            tries += 1;
            // retry only after an explicit rejection
            if rejected(&r) && tries < 3 {
                continue;
            }
            break r;
        };
        if !ok(&r, DATA) {
            return Err(Error(format!(
                "Write failed at byte {} ({}). The update was not finished: enter update mode again and flash again (stock or modded).",
                off - HDR,
                res(&r)
            )));
        }
        off += piece.len();
        seq = seq.wrapping_add(1);
        progress((off - HDR) as f64 / total);
    }
    let r = exchange(io, END, 0, &[], 3000)?;
    if rejected(&r) {
        return Err(Error(format!(
            "Iron rejected the end of the update ({}). Enter update mode again and flash again.",
            res(&r)
        )));
    }
    let r = exchange(io, BOOT, 0, &[], 1500)?;
    if rejected(&r) {
        return Err(Error(format!(
            "Iron rejected the final step ({}). Enter update mode again and flash again.",
            res(&r)
        )));
    }
    Ok(if r.is_some() {
        FlashResult::Confirmed
    } else {
        FlashResult::Unconfirmed
    })
}
