//! Recognizing V217 and applying (or reverting) every option. Mirrors the HTML tool's core exactly.
use crate::atk::crc32;
use crate::data::{data, hex_decode, hex_encode};
use crate::Error;

/// The four UI colors: patch-data key, stock RGB565 value, description.
pub const COLOR_KEYS: [(&str, u16, &str); 4] = [
    ("0xfc63", 0xFC63, "Main temperature, headers, highlights"),
    ("0x4dc", 0x04DC, "Setpoint, values, power bar"),
    ("0x2945", 0x2945, "Side panels and pill backgrounds"),
    ("0xc638", 0xC638, "Small labels and outlines"),
];
pub const STOCK_COLORS: [u16; 4] = [0xFC63, 0x04DC, 0x2945, 0xC638];
pub const STOCK_VER_TEXT: &str = "T90{model}  V:{version}";
pub const LOGO_W: usize = 160;
pub const LOGO_H: usize = 40;
pub const LOGO_BYTES: usize = LOGO_W * LOGO_H * 2;

/// Temperature readout: stock behaviour, or snap to the setpoint within ±n °C (0 = never).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snap {
    Stock,
    Within(u8),
}

impl Snap {
    pub fn as_str(&self) -> String {
        match self {
            Snap::Stock => "stock".into(),
            Snap::Within(n) => n.to_string(),
        }
    }
    pub fn parse(s: &str) -> Option<Snap> {
        if s == "stock" {
            return Some(Snap::Stock);
        }
        match s.parse::<u8>() {
            Ok(n) if n <= 7 && s == n.to_string() => Some(Snap::Within(n)),
            _ => None,
        }
    }
}

/// Auto-rotation axis order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rot {
    Stock,
    Swapped,
}

impl Rot {
    pub fn as_str(&self) -> &'static str {
        match self {
            Rot::Stock => "stock",
            Rot::Swapped => "swapped",
        }
    }
    pub fn parse(s: &str) -> Option<Rot> {
        match s {
            "stock" => Some(Rot::Stock),
            "swapped" => Some(Rot::Swapped),
            _ => None,
        }
    }
}

/// Every option the tool can change. `Settings::stock()` gives back the original V217.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub snap: Snap,
    pub rot: Rot,
    pub tools: bool,
    /// RGB565, in `COLOR_KEYS` order.
    pub colors: [u16; 4],
    /// New-reading weight out of 16.
    pub smooth: u32,
    /// Logo pause, in 50 ms ticks minus one.
    pub boot: u32,
    pub min: u32,
    pub max: u32,
    pub pstep: u32,
    /// Setpoint screen timeout, 50 ms ticks.
    pub tsp: u32,
    /// Menu timeout, 50 ms ticks.
    pub tmenu: u32,
    /// Less overshoot: the controller's integral part starts closer to the setpoint.
    pub settle: bool,
    /// Keep heating while the setpoint screen is open.
    pub setheat: bool,
    /// Extra heater protection: stuck sensor, stuck heater, no restart loop on a handle-sensor fault.
    pub protect: bool,
    /// Version text with `{model}`/`{version}` tokens; `None` is stock.
    pub ver: Option<String>,
    /// 160×40 RGB565 little-endian, row-major; `None` is the stock logo.
    pub logo: Option<Vec<u8>>,
}

impl Settings {
    pub fn stock() -> Settings {
        Settings {
            snap: Snap::Stock,
            rot: Rot::Stock,
            tools: false,
            colors: STOCK_COLORS,
            smooth: 6,
            boot: 0x18,
            min: 80,
            max: 450,
            pstep: 10,
            tsp: 0x32,
            tmenu: 0x64,
            settle: false,
            setheat: false,
            protect: false,
            ver: None,
            logo: None,
        }
    }
}

/// What `inspect` found in a firmware image.
#[derive(Clone, Debug)]
pub struct Info {
    pub settings: Settings,
    /// Byte-identical to stock V217.
    pub stock: bool,
}

fn u16_at(p: &[u8], o: usize) -> u16 {
    p[o] as u16 | (p[o + 1] as u16) << 8
}
fn put16(p: &mut [u8], o: usize, v: u16) {
    p[o] = v as u8;
    p[o + 1] = (v >> 8) as u8;
}
fn is_movw(p: &[u8], o: usize) -> bool {
    u16_at(p, o) & 0xFBF0 == 0xF240 && u16_at(p, o + 2) & 0x8000 == 0
}
fn movw_imm(p: &[u8], o: usize) -> u16 {
    let (h1, h2) = (u16_at(p, o), u16_at(p, o + 2));
    ((h1 & 0xF) << 12) | (((h1 >> 10) & 1) << 11) | (((h2 >> 12) & 7) << 8) | (h2 & 0xFF)
}
fn set_movw_imm(p: &mut [u8], o: usize, imm: u16) {
    let (h1, h2) = (u16_at(p, o), u16_at(p, o + 2));
    put16(
        p,
        o,
        (h1 & 0xFBF0) | ((imm >> 12) & 0xF) | (((imm >> 11) & 1) << 10),
    );
    put16(
        p,
        o + 2,
        (h2 & 0x0F00) | (((imm >> 8) & 7) << 12) | (imm & 0xFF),
    );
}

/// `adds r1,r0,#n ; cmp r1,#2n ; bhi +0 ; mov r4,r6`
pub fn snap_bytes(n: u8) -> [u8; 8] {
    let n = n as u16;
    let h = [0x1C01 | (n << 6), 0x2900 | (2 * n), 0xD800, 0x4634];
    let mut b = [0u8; 8];
    for (i, v) in h.iter().enumerate() {
        put16(&mut b, 2 * i, *v);
    }
    b
}

fn read_snap(p: &[u8]) -> Option<Snap> {
    let d = data();
    let cur = &p[d.raw.snap..d.raw.snap + 8];
    if hex_encode(cur) == d.raw.snap_stock {
        return Some(Snap::Stock);
    }
    (0..=7u8).find(|&n| cur == snap_bytes(n)).map(Snap::Within)
}

fn read_region(p: &[u8], k: &str) -> Vec<u8> {
    data()
        .region(k)
        .iter()
        .flat_map(|&(o, l)| p[o..o + l].iter().copied())
        .collect()
}
fn write_region(p: &mut [u8], k: &str, bytes: &[u8]) {
    let mut i = 0;
    for (o, l) in data().region(k) {
        p[o..o + l].copy_from_slice(&bytes[i..i + l]);
        i += l;
    }
}

// ---- option encoders / decoders ----

/// Low-byte immediates (movs/cmp/adds/subs Rd,#imm8): every even byte of the stock region.
fn enc_low(k: &str, v: u32) -> Vec<u8> {
    let mut b = data().stock(k).to_vec();
    for i in (0..b.len()).step_by(2) {
        b[i] = v as u8;
    }
    b
}
fn dec_low(k: &str, cur: &[u8]) -> Option<u32> {
    let v = cur[0] as u32;
    (cur == enc_low(k, v).as_slice()).then_some(v)
}

/// Thumb-2 modified immediate (mov.w / cmp.w).
fn imm12_for(v: u32) -> Option<u16> {
    if v <= 255 {
        Some(v as u16)
    } else if v.is_multiple_of(2) && (256..=510).contains(&v) {
        Some(0xF80 | ((v as u16 >> 1) & 0x7F))
    } else {
        None
    }
}
fn enc_max(v: u32) -> Option<Vec<u8>> {
    let i12 = imm12_for(v)?;
    let mut b = data().stock("max").to_vec();
    for i in (0..b.len()).step_by(4) {
        let mut h1 = u16_at(&b, i);
        let mut h2 = u16_at(&b, i + 2);
        h1 = (h1 & !0x0400) | (((i12 >> 11) & 1) << 10);
        h2 = (h2 & !0x70FF) | (((i12 >> 8) & 7) << 12) | (i12 & 0xFF);
        put16(&mut b, i, h1);
        put16(&mut b, i + 2, h2);
    }
    Some(b)
}
fn dec_max(cur: &[u8]) -> Option<u32> {
    let (h1, h2) = (u16_at(cur, 0), u16_at(cur, 2));
    let i12 = (((h1 >> 10) & 1) << 11) | (((h2 >> 12) & 7) << 8) | (h2 & 0xFF);
    let v = if i12 < 256 {
        i12 as u32
    } else {
        (((i12 & 0x7F) | 0x80) as u32) << 1
    };
    (enc_max(v)? == cur).then_some(v)
}

fn enc_smooth(w: u32) -> Vec<u8> {
    if w == 6 {
        return data().stock("smooth").to_vec();
    }
    let w = w as u16;
    let h = [
        0x2000 | w,
        0x4360,
        0x2100 | (16 - w),
        0x4369,
        0x1840,
        0x1104,
        0xBF00,
        0xBF00,
    ];
    let mut b = vec![0u8; 16];
    for (i, v) in h.iter().enumerate() {
        put16(&mut b, 2 * i, *v);
    }
    b
}
fn dec_smooth(cur: &[u8]) -> Option<u32> {
    (1..=16).find(|&w| enc_smooth(w) == cur)
}

/// Version text to the firmware's printf format: `{model}` → `%s`, `{version}` → `%1d.%1d.%1d`.
pub fn ver_to_format(t: &str) -> Result<String, Error> {
    if !t.bytes().all(|c| (0x20..=0x7e).contains(&c)) {
        return Err(Error::new("Version text: use plain ASCII characters only."));
    }
    if t.matches("{model}").count() > 1 || t.matches("{version}").count() > 1 {
        return Err(Error::new("Version text: use each token at most once."));
    }
    let (im, iv) = (t.find("{model}"), t.find("{version}"));
    if let Some(iv) = iv {
        if !matches!(im, Some(im) if im < iv) {
            return Err(Error::new(
                "Version text: {version} needs {model} before it.",
            ));
        }
    }
    let f =
        t.replace('%', "%%")
            .replacen("{model}", "%s", 1)
            .replacen("{version}", "%1d.%1d.%1d", 1);
    if f.len() > 23 {
        return Err(Error(format!(
            "Version text is too long ({} of 23 bytes after expanding tokens).",
            f.len()
        )));
    }
    Ok(f)
}
fn format_to_ver(f: &str) -> String {
    f.replacen("%1d.%1d.%1d", "{version}", 1)
        .replacen("%s", "{model}", 1)
        .replace("%%", "%")
}
fn enc_ver(t: Option<&str>) -> Result<Vec<u8>, Error> {
    let Some(t) = t else {
        return Ok(data().stock("ver").to_vec());
    };
    let f = ver_to_format(t)?;
    let mut b = vec![0u8; 24];
    b[..f.len()].copy_from_slice(f.as_bytes());
    Ok(b)
}
/// `Ok(None)` = stock text, `Err` = unrecognized.
fn dec_ver(cur: &[u8]) -> Result<Option<String>, ()> {
    if cur == data().stock("ver") {
        return Ok(None);
    }
    let s: String = cur
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as char)
        .collect();
    let t = format_to_ver(&s);
    match enc_ver(Some(&t)) {
        Ok(b) if b == cur => Ok(Some(t)),
        _ => Err(()),
    }
}

/// On/off options: the region holds either the stock bytes or the patched ones.
fn enc_flag(k: &str, on: bool) -> Vec<u8> {
    if on { data().on(k) } else { data().stock(k) }.to_vec()
}
fn dec_flag(k: &str, cur: &[u8]) -> Option<bool> {
    [false, true].into_iter().find(|&on| enc_flag(k, on) == cur)
}

fn check(ok: bool, msg: &str) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(msg))
    }
}

/// Encodes every generic option region, checking each value against safe limits.
fn encode_options(s: &Settings) -> Result<Vec<(&'static str, Vec<u8>)>, Error> {
    check(s.smooth >= 1 && s.smooth <= 16, "Bad smoothing")?;
    check(s.boot <= 0x18, "Bad boot pause")?;
    check(
        (50..=200).contains(&s.min),
        "Lowest setpoint must be 50 to 200 °C",
    )?;
    check(
        (300..=450).contains(&s.max) && s.max.is_multiple_of(2),
        "Highest setpoint must be an even number from 300 to 450 °C",
    )?;
    check(
        (1..=50).contains(&s.pstep),
        "Preset step must be 1 to 50 °C",
    )?;
    check((10..=250).contains(&s.tsp), "Bad setpoint timeout")?;
    check((20..=250).contains(&s.tmenu), "Bad menu timeout")?;
    let logo = match &s.logo {
        None => data().stock("logo").to_vec(),
        Some(l) if l.len() == LOGO_BYTES => l.clone(),
        Some(_) => return Err(Error::new("Bad logo")),
    };
    Ok(vec![
        ("smooth", enc_smooth(s.smooth)),
        ("boot", vec![s.boot as u8, 0x29]),
        ("min", enc_low("min", s.min)),
        (
            "max",
            enc_max(s.max).ok_or_else(|| Error(format!("Value cannot be encoded: {}", s.max)))?,
        ),
        ("pstep", enc_low("pstep", s.pstep)),
        ("tsp", enc_low("tsp", s.tsp)),
        ("tmenu", enc_low("tmenu", s.tmenu)),
        ("settle", enc_flag("settle", s.settle)),
        ("setheat", enc_flag("setheat", s.setheat)),
        ("protect", enc_flag("protect", s.protect)),
        ("ver", enc_ver(s.ver.as_deref())?),
        ("logo", logo),
    ])
}

/// Checks the image is stock V217, or V217 changed only by this tool, and returns its current settings.
/// `full` is the decoded payload (with the Tools screen appended, if present).
pub fn inspect(full: &[u8]) -> Result<Info, Error> {
    let d = data();
    let r = &d.raw;
    let blob = &d.tools_blob;
    let tools = if full.len() == r.tools.cave + blob.len() {
        if full[r.tools.cave..] != blob[..] || full[r.size..r.tools.cave].iter().any(|&x| x != 0xFF)
        {
            return Err(Error::new(
                "Unsupported firmware: unknown extra code at the end.",
            ));
        }
        true
    } else if full.len() != r.size {
        return Err(Error::new(
            "Unsupported firmware: this tool only knows stock v1.1.7 (V217), and the size differs.",
        ));
    } else {
        false
    };
    let payload = &full[..r.size];
    for (o, st, nw) in &r.tools.patches {
        let cur = hex_encode(&payload[*o..o + st.len() / 2]);
        if cur != if tools { nw } else { st }.as_str() {
            return Err(Error::new(
                "Tools screen patch is inconsistent; start from the stock file.",
            ));
        }
    }
    let mut m = payload.to_vec();
    let mut zero = |o: usize, l: usize| m[o..o + l].fill(0);
    for (o, st, _) in &r.tools.patches {
        zero(*o, st.len() / 2);
    }
    for sites in r.sites.values() {
        for &o in sites {
            if !is_movw(payload, o) {
                return Err(Error::new(
                    "Unsupported firmware: code at a patch location is different from v1.1.7 (V217).",
                ));
            }
            zero(o, 4);
        }
    }
    for &o in &r.table_c638 {
        zero(o, 2);
    }
    zero(r.snap, 8);
    zero(r.rot, 2);
    for reg in r.regions.values() {
        for (o, l) in reg.spans() {
            zero(o, l);
        }
    }
    if crc32(&m) != r.masked_crc {
        return Err(Error::new(
            "Unsupported firmware: this is not v1.1.7 (V217), or it was changed by something other than this tool.",
        ));
    }
    let snap = read_snap(payload);
    let rc = hex_encode(&payload[r.rot..r.rot + 2]);
    let rot = if rc == r.rot_stock {
        Rot::Stock
    } else if rc == r.rot_swapped {
        Rot::Swapped
    } else {
        return Err(Error::new("The auto-rotation code has unknown contents."));
    };
    let Some(snap) = snap else {
        return Err(Error::new(
            "The temperature-readout code has unknown contents.",
        ));
    };
    let mut colors = [0u16; 4];
    for (i, (k, _, _)) in COLOR_KEYS.iter().enumerate() {
        let mut vals: Vec<u16> = r.sites[*k].iter().map(|&o| movw_imm(payload, o)).collect();
        if *k == "0xc638" {
            vals.extend(r.table_c638.iter().map(|&o| u16_at(payload, o)));
        }
        if vals.iter().any(|&v| v != vals[0]) {
            return Err(Error::new(
                "Color slots are inconsistent; start from the stock file.",
            ));
        }
        colors[i] = vals[0];
    }
    let bad = |k: &str| {
        Error(format!(
            "Unrecognized contents in the \"{k}\" area; start from the stock file."
        ))
    };
    let boot = read_region(payload, "boot");
    let logo = read_region(payload, "logo");
    let settings = Settings {
        snap,
        rot,
        tools,
        colors,
        smooth: dec_smooth(&read_region(payload, "smooth")).ok_or_else(|| bad("smooth"))?,
        boot: if boot[1] == 0x29 && boot[0] <= 0x18 {
            boot[0] as u32
        } else {
            return Err(bad("boot"));
        },
        min: dec_low("min", &read_region(payload, "min")).ok_or_else(|| bad("min"))?,
        max: dec_max(&read_region(payload, "max")).ok_or_else(|| bad("max"))?,
        pstep: dec_low("pstep", &read_region(payload, "pstep")).ok_or_else(|| bad("pstep"))?,
        tsp: dec_low("tsp", &read_region(payload, "tsp")).ok_or_else(|| bad("tsp"))?,
        tmenu: dec_low("tmenu", &read_region(payload, "tmenu")).ok_or_else(|| bad("tmenu"))?,
        settle: dec_flag("settle", &read_region(payload, "settle")).ok_or_else(|| bad("settle"))?,
        setheat: dec_flag("setheat", &read_region(payload, "setheat"))
            .ok_or_else(|| bad("setheat"))?,
        protect: dec_flag("protect", &read_region(payload, "protect"))
            .ok_or_else(|| bad("protect"))?,
        ver: dec_ver(&read_region(payload, "ver")).map_err(|_| bad("ver"))?,
        logo: if logo == d.stock("logo") {
            None
        } else {
            Some(logo)
        },
    };
    Ok(Info {
        settings,
        stock: !tools && crc32(payload) == r.stock_crc,
    })
}

/// Applies `s` to a recognized V217 payload (stock or modified). Every option is written, so
/// `Settings::stock()` restores the original bytes.
pub fn apply_mods(full: &[u8], s: &Settings) -> Result<Vec<u8>, Error> {
    let d = data();
    let r = &d.raw;
    if full.len() < r.size {
        return Err(Error::new(
            "Unsupported firmware: this tool only knows stock v1.1.7 (V217), and the size differs.",
        ));
    }
    let mut p = full[..r.size].to_vec();
    for (o, st, nw) in &r.tools.patches {
        let b = hex_decode(if s.tools { nw } else { st });
        p[*o..o + b.len()].copy_from_slice(&b);
    }
    match s.snap {
        Snap::Stock => p[r.snap..r.snap + 8].copy_from_slice(&hex_decode(&r.snap_stock)),
        Snap::Within(n) if n <= 7 => p[r.snap..r.snap + 8].copy_from_slice(&snap_bytes(n)),
        Snap::Within(_) => return Err(Error::new("Bad snap value")),
    }
    let rb = hex_decode(if s.rot == Rot::Swapped {
        &r.rot_swapped
    } else {
        &r.rot_stock
    });
    p[r.rot..r.rot + 2].copy_from_slice(&rb);
    for (k, bytes) in encode_options(s)? {
        write_region(&mut p, k, &bytes);
    }
    for (i, (k, _, _)) in COLOR_KEYS.iter().enumerate() {
        let v = s.colors[i];
        for &o in &r.sites[*k] {
            set_movw_imm(&mut p, o, v);
        }
        if *k == "0xc638" {
            for &o in &r.table_c638 {
                put16(&mut p, o, v);
            }
        }
    }
    if !s.tools {
        return Ok(p);
    }
    let mut out = vec![0xFF; r.tools.cave + d.tools_blob.len()];
    out[..p.len()].copy_from_slice(&p);
    out[r.tools.cave..].copy_from_slice(&d.tools_blob);
    Ok(out)
}

/// Builds the modified `.atk` and re-inspects it before handing it out.
pub fn build_modified(atk: &crate::Atk, s: &Settings) -> Result<Vec<u8>, Error> {
    let out = crate::build_atk(&atk.header, &apply_mods(&atk.payload, s)?);
    inspect(&crate::parse_atk(&out)?.payload)?;
    Ok(out)
}
