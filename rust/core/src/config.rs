//! Settings file (JSON), compatible with the HTML tool in both directions.
use crate::patch::{apply_mods, Rot, Settings, Snap, COLOR_KEYS, LOGO_BYTES};
use crate::Error;
use serde_json::{json, Map, Value};

/// Same layout and order as the HTML tool's `exportConfig`.
pub fn export_config(s: &Settings) -> String {
    let mut colors = Map::new();
    for (i, (k, _, _)) in COLOR_KEYS.iter().enumerate() {
        colors.insert((*k).into(), json!(s.colors[i]));
    }
    let c = json!({
        "app": "T90ABC Customizer", "format": 1, "firmware": "V217",
        "snap": s.snap.as_str(), "rot": s.rot.as_str(), "tools": s.tools,
        "smooth": s.smooth, "boot": s.boot, "min": s.min, "max": s.max,
        "pstep": s.pstep, "tsp": s.tsp, "tmenu": s.tmenu,
        "settle": s.settle, "setheat": s.setheat, "protect": s.protect, "ver": s.ver,
        "colors": colors,
        "logo": s.logo.as_ref().map(|l| crate::b64_encode(l)),
    });
    serde_json::to_string_pretty(&c).unwrap()
}

/// Reads a settings file and validates it fully against `payload` (any recognized V217 image).
pub fn import_config(text: &str, payload: &[u8]) -> Result<Settings, Error> {
    let c: Value = serde_json::from_str(text)
        .map_err(|_| Error::new("This is not a settings file (not valid JSON)."))?;
    let app = c.get("app").and_then(Value::as_str);
    if !matches!(app, Some("T90ABC Customizer" | "T90 Firmware Modder"))
        || c.get("format") != Some(&json!(1))
    {
        return Err(Error::new("This is not a T90ABC Customizer settings file."));
    }
    match c.get("firmware") {
        Some(Value::String(f)) if f == "V217" => {}
        f => {
            let shown = match f {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => "undefined".into(),
            };
            return Err(Error(format!(
                "Settings are for firmware {shown}, this tool supports V217."
            )));
        }
    }
    let invalid = || Error::new("Settings file has invalid values.");
    let mut s = Settings::stock();
    if let Some(v) = c.get("snap") {
        s.snap = v
            .as_str()
            .ok_or_else(invalid)
            .and_then(|x| Snap::parse(x).ok_or_else(|| Error::new("Bad snap value")))?;
    }
    if let Some(v) = c.get("rot") {
        s.rot = v
            .as_str()
            .ok_or_else(invalid)
            .and_then(|x| Rot::parse(x).ok_or_else(|| Error::new("Bad rotation value")))?;
    }
    for (k, slot) in [
        ("tools", &mut s.tools),
        ("settle", &mut s.settle),
        ("setheat", &mut s.setheat),
        ("protect", &mut s.protect),
    ] {
        if let Some(v) = c.get(k) {
            *slot = v.as_bool().ok_or_else(invalid)?;
        }
    }
    for (k, slot) in [
        ("smooth", &mut s.smooth),
        ("boot", &mut s.boot),
        ("min", &mut s.min),
        ("max", &mut s.max),
        ("pstep", &mut s.pstep),
        ("tsp", &mut s.tsp),
        ("tmenu", &mut s.tmenu),
    ] {
        if let Some(v) = c.get(k) {
            *slot = v
                .as_u64()
                .filter(|&n| n <= u32::MAX as u64)
                .ok_or_else(invalid)? as u32;
        }
    }
    s.ver = match c.get("ver") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return Err(invalid()),
    };
    for (i, (k, stock, _)) in COLOR_KEYS.iter().enumerate() {
        s.colors[i] = match c.get("colors").and_then(|m| m.get(*k)) {
            None => *stock,
            Some(v) => v
                .as_u64()
                .filter(|&n| n <= 0xFFFF)
                .ok_or_else(|| Error::new("Settings file has an invalid color."))?
                as u16,
        };
    }
    s.logo = match c.get("logo") {
        None | Some(Value::Null) => None,
        Some(Value::String(b)) if b.is_empty() => None,
        Some(Value::String(b)) => {
            let l = crate::b64_decode(b)
                .map_err(|_| Error::new("Settings file has a damaged logo."))?;
            if l.len() != LOGO_BYTES {
                return Err(Error::new("Settings file has a logo of the wrong size."));
            }
            Some(l)
        }
        Some(_) => return Err(Error::new("Settings file has a damaged logo.")),
    };
    apply_mods(payload, &s)?; // full validation of every value
    Ok(s)
}
