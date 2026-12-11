//! Port of tests/flash.test.js: the flash protocol against a simulated bootloader.
mod common;
use common::*;
use std::collections::{HashSet, VecDeque};
use std::time::Duration;
use t90_core::flash::*;
use t90_core::*;

#[derive(Default)]
struct Opts {
    reject_once: Vec<usize>,
    reject_always: Option<usize>,
    busy_start: u32,
    silent: bool,
    no_boot_reply: bool,
}

#[derive(Default)]
struct MockBoot {
    o: Opts,
    q: VecDeque<Vec<u8>>,
    hdr: Option<Vec<u8>>,
    started: bool,
    data: Vec<u8>,
    seq_exp: u8,
    ended: bool,
    booted: bool,
    frames: usize,
    errors: Vec<String>,
    reject_once: HashSet<usize>,
}

impl MockBoot {
    fn new(o: Opts) -> MockBoot {
        let reject_once = o.reject_once.iter().copied().collect();
        MockBoot {
            o,
            reject_once,
            ..Default::default()
        }
    }
    fn reply(&mut self, func: u8, seq: u8, res: u8) {
        let mut f = vec![0u8; 64];
        f[..5].copy_from_slice(&[0xDF, func, seq, 1, res]);
        let s = f[..5].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        f[5] = 0u8.wrapping_sub(s);
        self.q.push_back(f);
    }
}

impl FlashIo for MockBoot {
    fn send(&mut self, f: &[u8; 64]) -> Result<(), Error> {
        self.frames += 1;
        if !frame_ok(f) {
            self.errors.push("chk".into());
        }
        if f[0] != 0xAF {
            self.errors.push("addr".into());
        }
        let (func, seq, n) = (f[1], f[2], f[3] as usize);
        let d = f[4..4 + n].to_vec();
        if self.o.silent {
            return Ok(());
        }
        match func {
            fn_code::INFO => {
                let mut r = vec![0u8; 64];
                r[..6].copy_from_slice(&[0xDF, 0x10, 0, 2, 1, 2]);
                r[6] = 0u8.wrapping_sub(r[..6].iter().fold(0u8, |a, &b| a.wrapping_add(b)));
                self.q.push_back(r);
            }
            fn_code::FWINFO => {
                self.hdr = Some(d);
                self.reply(func, 0, 0);
            }
            fn_code::START => {
                if self.hdr.is_none() {
                    self.errors.push("start before hdr".into());
                }
                while self.o.busy_start > 0 {
                    self.o.busy_start -= 1;
                    self.reply(func, 0, 2);
                }
                self.started = true;
                self.reply(func, 0, 0);
            }
            fn_code::DATA => {
                if !self.started {
                    self.errors.push("data before start".into());
                }
                let idx = self.data.len() / 32;
                if self.o.reject_always == Some(idx) || self.reject_once.remove(&idx) {
                    self.reply(func, seq, 4);
                    return Ok(());
                }
                if seq != self.seq_exp {
                    self.errors.push(format!("seq {seq} exp {}", self.seq_exp));
                }
                self.seq_exp = self.seq_exp.wrapping_add(1);
                self.data.extend(d);
                self.reply(func, seq, 0);
            }
            fn_code::END => {
                self.ended = true;
                self.reply(func, 0, 0);
            }
            fn_code::BOOT => {
                self.booted = true;
                if !self.o.no_boot_reply {
                    self.reply(func, 0, 0);
                }
            }
            _ => self.errors.push(format!("unknown fn {func}")),
        }
        Ok(())
    }
    fn recv(&mut self, t: Duration) -> Result<Option<Vec<u8>>, Error> {
        if let Some(r) = self.q.pop_front() {
            return Ok(Some(r));
        }
        std::thread::sleep(t.min(Duration::from_millis(5)));
        Ok(self.q.pop_front())
    }
    fn drain(&mut self) {
        self.q.clear();
    }
}

fn run(m: &mut MockBoot, atk: &[u8]) -> Result<FlashResult, Error> {
    flash_atk(m, atk, &mut |_| {}, &mut |_| {})
}

#[test]
fn frame_layout() {
    let f = build_frame(fn_code::DATA, 7, &[1, 2, 3]);
    assert_eq!(
        &f[..8],
        &[
            0xAF,
            0x13,
            7,
            3,
            1,
            2,
            3,
            0u8.wrapping_sub(0xAF + 0x13 + 7 + 3 + 6)
        ]
    );
    assert!(frame_ok(&f));
}

#[test]
fn flashes_stock_and_modded() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let modded = build_modified(
        &a,
        &Settings {
            snap: Snap::Within(1),
            rot: Rot::Swapped,
            tools: true,
            ..Settings::stock()
        },
    )
    .unwrap();
    for atk in [&stock, &modded] {
        let mut m = MockBoot::new(Opts {
            busy_start: 2,
            ..Default::default()
        });
        let mut last = 0.0;
        let r = flash_atk(&mut m, atk, &mut |p| last = p, &mut |_| {}).unwrap();
        assert_eq!(r, FlashResult::Confirmed);
        assert!(m.errors.is_empty(), "{:?}", m.errors);
        assert_eq!(m.hdr.as_deref(), Some(&atk[..13]));
        assert_eq!(m.data, atk[13..]);
        assert!(m.ended && m.booted);
        assert_eq!(last, 1.0);
    }
}

#[test]
fn retries_and_failures() {
    let Some(stock) = stock() else { return };
    let mut m = MockBoot::new(Opts {
        reject_once: vec![5, 100],
        ..Default::default()
    });
    run(&mut m, &stock).unwrap();
    assert!(
        m.errors.is_empty() && m.data == stock[13..],
        "chunks rejected once are retried"
    );

    assert!(run(
        &mut MockBoot::new(Opts {
            reject_always: Some(50),
            ..Default::default()
        }),
        &stock
    )
    .is_err());
    assert!(run(
        &mut MockBoot::new(Opts {
            silent: true,
            ..Default::default()
        }),
        &stock
    )
    .is_err());
    let r = run(
        &mut MockBoot::new(Opts {
            no_boot_reply: true,
            ..Default::default()
        }),
        &stock,
    )
    .unwrap();
    assert_eq!(r, FlashResult::Unconfirmed);

    let mut b = stock.clone();
    b[0] = 0;
    let mut m = MockBoot::new(Opts::default());
    assert!(
        run(&mut m, &b).is_err() && m.frames == 0,
        "non-.atk file refused before sending"
    );
    let mut j = stock.clone();
    j[13..45].fill(0);
    let mut m = MockBoot::new(Opts::default());
    assert!(
        run(&mut m, &j).is_err() && m.frames == 0,
        "non-firmware payload refused before sending"
    );
}
