#![allow(dead_code)]
use t90_core::*;

/// Stock V217 from `T90_ATK`, or `None` (the test then skips: the file is not redistributable).
pub fn stock() -> Option<Vec<u8>> {
    match std::env::var("T90_ATK") {
        Ok(p) => Some(std::fs::read(&p).unwrap_or_else(|e| panic!("cannot read T90_ATK={p}: {e}"))),
        Err(_) => {
            eprintln!("T90_ATK not set: skipping test that needs the stock V217 file");
            None
        }
    }
}

pub fn test_logo() -> Vec<u8> {
    (0..LOGO_BYTES).map(|i| ((i * 7) & 255) as u8).collect()
}

/// Every option changed (same values as tests/core.test.js).
pub fn all_options() -> Settings {
    Settings {
        snap: Snap::Within(2),
        rot: Rot::Swapped,
        tools: true,
        colors: [
            color::hex_to_565("#00ff00").unwrap(),
            color::hex_to_565("#ffffff").unwrap(),
            color::hex_to_565("#202040").unwrap(),
            color::hex_to_565("#ff0000").unwrap(),
        ],
        smooth: 10,
        boot: 2,
        min: 60,
        max: 420,
        pstep: 5,
        tsp: 120,
        tmenu: 200,
        settle: true,
        setheat: true,
        protect: true,
        ver: Some("My {model} V{version}".into()),
        logo: Some(test_logo()),
    }
}
