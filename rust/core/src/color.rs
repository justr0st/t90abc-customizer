//! RGB565 helpers (the screen's 16-bit color).

pub fn rgb_to_565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3)
}

/// Expands to 8-bit channels the same way the HTML tool does (rounded).
pub fn c565_to_rgb(c: u16) -> [u8; 3] {
    let to = |v: u16, max: u16| ((v as f64) * 255.0 / max as f64).round() as u8;
    [
        to((c >> 11) & 31, 31),
        to((c >> 5) & 63, 63),
        to(c & 31, 31),
    ]
}

pub fn c565_to_hex(c: u16) -> String {
    let [r, g, b] = c565_to_rgb(c);
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn hex_to_565(h: &str) -> Option<u16> {
    let h = h.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(rgb_to_565(p(0)?, p(2)?, p(4)?))
}
