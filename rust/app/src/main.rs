#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! T90ABC Customizer: window by default, command line with a subcommand.
mod cli;
mod gui;
mod logo;
mod usb;

use clap::Parser;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_cli = args.len() > 1 && !args[1].to_ascii_lowercase().ends_with(".atk");
    #[cfg(windows)]
    if is_cli {
        // A GUI-subsystem exe has no console: borrow the one it was started from.
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(
                windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
            )
        };
    }
    let _ = is_cli;
    let cli = cli::Cli::parse();
    match cli.cmd {
        Some(cmd) => {
            if let Err(e) = cli::run(cmd) {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
        }
        None => {
            if let Err(e) = gui::run(cli.file) {
                eprintln!("Could not open the window: {e}");
                std::process::exit(1);
            }
        }
    }
}
