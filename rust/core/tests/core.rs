//! Port of tests/core.test.js, plus checks that need no firmware file.
mod common;
use common::*;
use t90_core::*;

#[test]
fn crc32_known_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}

#[test]
fn snap_bytes_match_hand_verified_patch() {
    assert_eq!(data::hex_encode(&snap_bytes(1)), "411c022900d83446");
}

#[test]
fn version_text_rules() {
    assert_eq!(
        ver_to_format("T90{model}  V:{version}").unwrap(),
        "T90%s  V:%1d.%1d.%1d"
    );
    assert_eq!(ver_to_format("100%").unwrap(), "100%%");
    for bad in ["{version} {model}", "é", &"x".repeat(30), "{model}{model}"] {
        assert!(ver_to_format(bad).is_err(), "{bad}");
    }
}

#[test]
fn colors_round_trip() {
    for c in [0u16, 0xFFFF, 0xFC63, 0x04DC, 0x2945, 0xC638, 0x1234] {
        assert_eq!(color::hex_to_565(&color::c565_to_hex(c)), Some(c));
    }
    assert_eq!(color::c565_to_hex(0xFC63), "#ff8e19");
}

#[test]
fn not_atk_rejected() {
    assert!(parse_atk(&[0u8; 100]).is_err());
}

#[test]
fn stock_recognized_and_round_trips() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let info = inspect(&a.payload).unwrap();
    assert!(info.stock);
    assert_eq!(info.settings, Settings::stock());
    assert_eq!(
        build_atk(
            &a.header,
            &apply_mods(&a.payload, &Settings::stock()).unwrap()
        ),
        stock
    );
    let mut bad = a.payload.clone();
    bad[0x9000] ^= 1;
    assert!(inspect(&bad).is_err(), "tampered firmware rejected");
    assert!(
        parse_atk(&stock[..5000]).is_err(),
        "truncated file rejected"
    );
}

#[test]
fn snap_options() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let s1 = apply_mods(
        &a.payload,
        &Settings {
            snap: Snap::Within(1),
            ..Settings::stock()
        },
    )
    .unwrap();
    assert_eq!(data::hex_encode(&s1[0x824e..0x8256]), "411c022900d83446");
    for n in [0, 2, 3, 5] {
        let s = Settings {
            snap: Snap::Within(n),
            ..Settings::stock()
        };
        let out = build_modified(&a, &s).unwrap();
        assert_eq!(
            inspect(&parse_atk(&out).unwrap().payload)
                .unwrap()
                .settings
                .snap,
            Snap::Within(n)
        );
    }
}

#[test]
fn heater_options() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let st = Settings::stock();
    assert!(!st.settle && !st.setheat && !st.protect, "off by default");
    let cases = [
        Settings {
            settle: true,
            ..st.clone()
        },
        Settings {
            setheat: true,
            ..st.clone()
        },
        Settings {
            protect: true,
            ..st.clone()
        },
    ];
    for s in &cases {
        let m = apply_mods(&a.payload, s).unwrap();
        let info = inspect(&m).unwrap();
        assert_eq!(&info.settings, s);
        assert!(!info.stock);
        assert_eq!(apply_mods(&m, &st).unwrap(), a.payload);
    }
    let hex = |s: &Settings, at: usize, n: usize| {
        let o = at - 0x0800_5000;
        data::hex_encode(&apply_mods(&a.payload, s).unwrap()[o..o + n])
    };
    assert_eq!(hex(&cases[0], 0x0800_D214, 4), "0000a041");
    assert_eq!(hex(&cases[1], 0x0801_5F62, 2), "0120");
    let mut half = apply_mods(&a.payload, &cases[2]).unwrap();
    half[0x0800_FC40 - 0x0800_5000] ^= 1;
    assert!(inspect(&half).is_err(), "damaged protection code rejected");
}

#[test]
fn all_options_round_trip_and_revert() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let all = all_options();
    let out = build_modified(&a, &all).unwrap();
    let m = parse_atk(&out).unwrap();
    let info = inspect(&m.payload).unwrap();
    assert_eq!(info.settings, all);
    assert!(!info.stock);
    assert_eq!(
        build_atk(
            &m.header,
            &apply_mods(&m.payload, &Settings::stock()).unwrap()
        ),
        stock
    );
    let bad: Vec<Settings> = vec![
        Settings {
            max: 460,
            ..all.clone()
        },
        Settings {
            max: 421,
            ..all.clone()
        },
        Settings {
            min: 20,
            ..all.clone()
        },
        Settings {
            ver: Some("{version} {model}".into()),
            ..all.clone()
        },
        Settings {
            ver: Some("é".into()),
            ..all.clone()
        },
        Settings {
            ver: Some("x".repeat(30)),
            ..all.clone()
        },
        Settings {
            smooth: 0,
            ..all.clone()
        },
        Settings {
            boot: 25,
            ..all.clone()
        },
        Settings {
            snap: Snap::Within(8),
            ..all.clone()
        },
        Settings {
            logo: Some(vec![0; 10]),
            ..all.clone()
        },
    ];
    for b in bad {
        assert!(apply_mods(&a.payload, &b).is_err(), "{b:?}");
    }
}

#[test]
fn settings_export_import() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let all = all_options();
    let json = export_config(&all);
    assert_eq!(import_config(&json, &a.payload).unwrap(), all);
    let modded = parse_atk(&build_modified(&a, &all).unwrap()).unwrap();
    assert_eq!(import_config(&json, &modded.payload).unwrap(), all);
    for t in [
        "{x",
        r#"{"app":"x","format":1}"#,
        &json.replace("\"V217\"", "\"V216\""),
    ] {
        assert!(import_config(t, &a.payload).is_err(), "{t}");
    }
    // older tool name and missing keys fall back to stock
    let minimal = r#"{"app":"T90 Firmware Modder","format":1,"firmware":"V217","snap":"0"}"#;
    assert_eq!(
        import_config(minimal, &a.payload).unwrap(),
        Settings {
            snap: Snap::Within(0),
            ..Settings::stock()
        }
    );
}

#[test]
fn reads_version_and_build_date() {
    let Some(stock) = stock() else { return };
    let a = parse_atk(&stock).unwrap();
    let id = identify(&a);
    assert_eq!(id.version, Some(117));
    assert_eq!(id.date, (2026, 11, 30));
    assert_eq!(id.describe(), "v1.1.7, built 2026-11-30");
    let modded = parse_atk(&build_modified(&a, &common::all_options()).unwrap()).unwrap();
    assert_eq!(identify(&modded), id, "patches leave the version alone");
}
