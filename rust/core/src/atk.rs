//! The `.atk` container: 13-byte header, then the payload XOR 0xFF.
use crate::Error;

pub const MAGIC: [u8; 6] = [0x08, 0x02, 0x0A, 0x01, 0xA0, 0x20];
pub const HDR: usize = 13;

#[derive(Clone, Debug)]
pub struct Atk {
    pub header: [u8; HDR],
    pub payload: Vec<u8>,
}

pub fn parse_atk(bytes: &[u8]) -> Result<Atk, Error> {
    if bytes.len() < HDR || bytes[..6] != MAGIC {
        return Err(Error::new("This is not a T90 .atk file (wrong header)."));
    }
    let size = u32::from_le_bytes(bytes[6..10].try_into().unwrap()) as usize;
    if size != bytes.len() - HDR {
        return Err(Error::new(
            "The file is truncated or corrupted (size in header does not match).",
        ));
    }
    let mut header = [0u8; HDR];
    header.copy_from_slice(&bytes[..HDR]);
    Ok(Atk {
        header,
        payload: bytes[HDR..].iter().map(|b| b ^ 0xFF).collect(),
    })
}

pub fn build_atk(header: &[u8; HDR], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HDR + payload.len());
    out.extend_from_slice(header);
    out[6..10].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend(payload.iter().map(|b| b ^ 0xFF));
    out
}

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB88320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
}
static CRC_TABLE: [u32; 256] = crc_table();

pub fn crc32(buf: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in buf {
        c = CRC_TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// What a firmware file says about itself, read without needing it to be V217.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirmwareId {
    /// Firmware version as the code stores it, e.g. 117 for v1.1.7. `None` if not found.
    pub version: Option<u16>,
    /// Build date from the file header (year, month, day).
    pub date: (u16, u8, u8),
}

impl FirmwareId {
    /// "v1.1.7, built 2026-11-30"
    pub fn describe(&self) -> String {
        let (y, m, d) = self.date;
        let date = format!("built {y}-{m:02}-{d:02}");
        match self.version {
            Some(v) => format!("v{}.{}.{}, {date}", v / 100, v / 10 % 10, v % 10),
            None => format!("unknown version, {date}"),
        }
    }
}

/// Reads the version and build date. The version is the immediate of the boot-time check
/// `ldrh r0,[r0,#4]; cmp r0,#ver` (80 88 vv 28), which resets the settings when they were
/// written by another firmware version. It must occur exactly once.
pub fn identify(atk: &Atk) -> FirmwareId {
    let p = &atk.payload;
    let mut hits = (0..p.len().saturating_sub(3))
        .step_by(2)
        .filter(|&i| p[i] == 0x80 && p[i + 1] == 0x88 && p[i + 3] == 0x28)
        .map(|i| p[i + 2] as u16);
    let version = match (hits.next(), hits.next()) {
        (Some(v), None) => Some(v),
        _ => None,
    };
    let h = &atk.header;
    FirmwareId {
        version,
        date: (2000 + h[10] as u16, h[11], h[12]),
    }
}
