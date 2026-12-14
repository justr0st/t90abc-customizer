//! Core of the T90ABC Customizer: .atk parsing, V217 recognition, patching, settings files and the
//! USB bootloader protocol. No UI and no USB library here, so it is easy to test.
mod atk;
pub mod color;
mod config;
pub mod data;
pub mod flash;
mod patch;

pub use atk::{build_atk, crc32, identify, parse_atk, Atk, FirmwareId, HDR, MAGIC};
pub use config::{export_config, import_config};
pub use patch::*;

use base64::Engine;

/// A user-facing error message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    pub fn new(msg: &str) -> Error {
        Error(msg.to_string())
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

pub(crate) fn b64_decode(s: &str) -> Result<Vec<u8>, base64::DecodeError> {
    base64::engine::general_purpose::STANDARD.decode(s.trim())
}
pub(crate) fn b64_encode(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}
