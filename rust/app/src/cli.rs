//! Command-line mode: the same core as the window, for scripts.
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use t90_core::{build_modified, export_config, import_config, inspect, parse_atk, Error};

#[derive(Parser)]
#[command(
    name = "t90abc",
    version,
    about = "Customize and flash ALIENTEK T90 firmware (stock v1.1.7, built 2026-11-30). Run without arguments to open the window."
)]
#[command(args_conflicts_with_subcommands = true)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
    /// Open this .atk in the window
    pub file: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Check a firmware file and print its current settings (settings-file JSON)
    Inspect { atk: PathBuf },
    /// Apply a settings file to a firmware file
    Patch {
        atk: PathBuf,
        /// Settings file (JSON, as exported by this tool or the HTML version)
        #[arg(short, long)]
        settings: PathBuf,
        /// Output .atk
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Save the settings of a firmware file to a settings file
    ExportSettings {
        atk: PathBuf,
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Flash an .atk to an iron in update mode (hold B, the button nearest the screen, while plugging in USB)
    Flash { atk: PathBuf },
}

fn read(p: &Path) -> Result<Vec<u8>, Error> {
    std::fs::read(p).map_err(|e| Error(format!("Cannot read {}: {e}", p.display())))
}
fn write(p: &Path, b: &[u8]) -> Result<(), Error> {
    std::fs::write(p, b).map_err(|e| Error(format!("Cannot write {}: {e}", p.display())))
}

pub fn run(cmd: Cmd) -> Result<(), Error> {
    match cmd {
        Cmd::Inspect { atk } => {
            let a = parse_atk(&read(&atk)?)?;
            let id = t90_core::identify(&a).describe();
            let info = inspect(&a.payload).map_err(|e| Error(format!("firmware {id}. {e}")))?;
            eprintln!(
                "{}: firmware {id}, {}",
                atk.display(),
                if info.stock {
                    "stock"
                } else {
                    "modified by this tool"
                }
            );
            println!("{}", export_config(&info.settings));
        }
        Cmd::Patch { atk, settings, out } => {
            let a = parse_atk(&read(&atk)?)?;
            inspect(&a.payload)?;
            let text = String::from_utf8(read(&settings)?)
                .map_err(|_| Error::new("This is not a settings file (not valid JSON)."))?;
            let s = import_config(&text, &a.payload)?;
            write(&out, &build_modified(&a, &s)?)?;
            eprintln!("Wrote {}", out.display());
        }
        Cmd::ExportSettings { atk, out } => {
            let a = parse_atk(&read(&atk)?)?;
            write(
                &out,
                export_config(&inspect(&a.payload)?.settings).as_bytes(),
            )?;
            eprintln!("Wrote {}", out.display());
        }
        Cmd::Flash { atk } => {
            let bytes = read(&atk)?;
            let mut last = -1i64;
            let r = crate::usb::flash(
                &bytes,
                &mut |p| {
                    let pct = (p * 100.0) as i64;
                    if pct / 10 != last / 10 {
                        eprintln!("{pct}%");
                        last = pct;
                    }
                },
                &mut |m| eprintln!("{m}"),
            )?;
            match r {
                t90_core::flash::FlashResult::Confirmed => eprintln!("Done. The iron is restarting."),
                t90_core::flash::FlashResult::Unconfirmed => eprintln!(
                    "Written, but the iron did not confirm the last step. Check that it starts normally; if it stays in update mode, flash again."
                ),
            }
        }
    }
    Ok(())
}
