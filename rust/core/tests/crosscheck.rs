//! Compares the Rust core with the HTML tool's core (run through Node) on the same settings:
//! the .atk files and the re-exported settings files must be byte-identical.
//! Needs T90_ATK, Node.js and the built dist/T90ABC_Customizer.html; skips otherwise.
mod common;
use common::*;
use std::path::PathBuf;
use std::process::Command;
use t90_core::*;

#[test]
fn matches_html_tool() {
    let Some(stock) = stock() else { return };
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node not found: skipping cross-check");
        return;
    }
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::temp_dir().join(format!("t90-crosscheck-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = parse_atk(&stock).unwrap();
    let all = all_options();
    let cases = [
        Settings::stock(),
        all.clone(),
        Settings {
            tools: false,
            rot: Rot::Stock,
            ..all.clone()
        },
        Settings {
            snap: Snap::Within(0),
            smooth: 16,
            boot: 0,
            min: 200,
            max: 300,
            pstep: 50,
            tsp: 10,
            tmenu: 250,
            settle: true,
            ..Settings::stock()
        },
        Settings {
            snap: Snap::Within(5),
            protect: true,
            smooth: 1,
            max: 450,
            ver: Some("100% {model}".into()),
            colors: [0, 0xFFFF, 0x1234, 0x8001],
            ..Settings::stock()
        },
    ];
    for (i, s) in cases.iter().enumerate() {
        let cfg = dir.join(format!("{i}.json"));
        let (out_atk, out_json) = (
            dir.join(format!("{i}.atk")),
            dir.join(format!("{i}.out.json")),
        );
        std::fs::write(&cfg, export_config(s)).unwrap();
        let st = Command::new("node")
            .arg(repo.join("tests/crosscheck.js"))
            .args([
                PathBuf::from(std::env::var("T90_ATK").unwrap()),
                cfg,
                out_atk.clone(),
                out_json.clone(),
            ])
            .status()
            .unwrap();
        assert!(st.success(), "node failed on case {i}");
        assert_eq!(
            std::fs::read(&out_atk).unwrap(),
            build_modified(&a, s).unwrap(),
            ".atk differs, case {i}"
        );
        assert_eq!(
            std::fs::read_to_string(&out_json).unwrap(),
            export_config(s),
            "settings file differs, case {i}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}
