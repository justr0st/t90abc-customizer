//! Patch data shared with the HTML tool: `src/patch-data.json`, embedded at compile time.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const JSON: &str = include_str!("../../../src/patch-data.json");

/// A patch region is either one `[offset, len]` span or a list of spans.
#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
pub enum Region {
    One(usize, usize),
    Many(Vec<(usize, usize)>),
}

impl Region {
    pub fn spans(&self) -> Vec<(usize, usize)> {
        match self {
            Region::One(o, l) => vec![(*o, *l)],
            Region::Many(v) => v.clone(),
        }
    }
}

#[derive(Deserialize, Debug)]
pub struct Tools {
    pub cave: usize,
    pub blob: String,
    /// `[offset, stock hex, tools hex]`
    pub patches: Vec<(usize, String, String)>,
}

#[derive(Deserialize, Debug)]
pub struct PatchData {
    pub sites: BTreeMap<String, Vec<usize>>,
    pub table_c638: Vec<usize>,
    pub snap: usize,
    pub snap_stock: String,
    pub masked_crc: u32,
    pub size: usize,
    pub stock_crc: u32,
    pub rot: usize,
    pub rot_stock: String,
    pub rot_swapped: String,
    pub regions: BTreeMap<String, Region>,
    pub stock_b64: BTreeMap<String, String>,
    /// Patched contents of the on/off option regions.
    pub on_b64: BTreeMap<String, String>,
    pub tools: Tools,
}

/// Decoded data plus the binary blobs it carries.
pub struct Data {
    pub raw: PatchData,
    pub tools_blob: Vec<u8>,
    pub stock: BTreeMap<String, Vec<u8>>,
    pub on: BTreeMap<String, Vec<u8>>,
}

impl Data {
    pub fn region(&self, k: &str) -> Vec<(usize, usize)> {
        self.raw.regions[k].spans()
    }
    pub fn stock(&self, k: &str) -> &[u8] {
        &self.stock[k]
    }
    pub fn on(&self, k: &str) -> &[u8] {
        &self.on[k]
    }
}

pub fn data() -> &'static Data {
    static D: OnceLock<Data> = OnceLock::new();
    D.get_or_init(|| {
        let raw: PatchData =
            serde_json::from_str(JSON).expect("embedded patch-data.json is invalid");
        let tools_blob = crate::b64_decode(&raw.tools.blob).expect("bad tools blob");
        let blobs = |m: &BTreeMap<String, String>| {
            m.iter()
                .map(|(k, v)| (k.clone(), crate::b64_decode(v).expect("bad patch blob")))
                .collect()
        };
        let (stock, on) = (blobs(&raw.stock_b64), blobs(&raw.on_b64));
        Data {
            raw,
            tools_blob,
            stock,
            on,
        }
    })
}

pub fn hex_decode(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).expect("bad hex"))
        .collect()
}

pub fn hex_encode(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
