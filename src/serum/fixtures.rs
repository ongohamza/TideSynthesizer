//! Synthetic test fixtures (no Xfer content). MINIMAL was generated once via
//! the zstd CLI from hand-encoded CBOR:
//! {"Env0":{"plainParams":{"kParamAttack":0.5}}} (float64), metadata
//! {"fileType":"SerumPreset","presetName":"T"}, XferJson container v2.
pub const MINIMAL: &[u8] = &[
    88, 102, 101, 114, 74, 115, 111, 110, 0, 43, 0, 0, 0, 0, 0, 0,
    0, 123, 34, 102, 105, 108, 101, 84, 121, 112, 101, 34, 58, 34, 83, 101,
    114, 117, 109, 80, 114, 101, 115, 101, 116, 34, 44, 34, 112, 114, 101, 115,
    101, 116, 78, 97, 109, 101, 34, 58, 34, 84, 34, 125, 42, 0, 0, 0,
    2, 0, 0, 0, 40, 181, 47, 253, 4, 104, 81, 1, 0, 161, 100, 69,
    110, 118, 48, 161, 107, 112, 108, 97, 105, 110, 80, 97, 114, 97, 109, 115,
    161, 108, 107, 80, 97, 114, 97, 109, 65, 116, 116, 97, 99, 107, 251, 63,
    224, 0, 0, 0, 0, 0, 0, 163, 154, 46, 93,
];

// ---- Synthetic CBOR/container builders (test-only; no Xfer content) ----

fn head(major: u8, n: u64) -> Vec<u8> {
    let mt = major << 5;
    if n < 24 {
        vec![mt | n as u8]
    } else if n <= u8::MAX as u64 {
        vec![mt | 24, n as u8]
    } else if n <= u16::MAX as u64 {
        let b = (n as u16).to_be_bytes();
        vec![mt | 25, b[0], b[1]]
    } else if n <= u32::MAX as u64 {
        let b = (n as u32).to_be_bytes();
        vec![mt | 26, b[0], b[1], b[2], b[3]]
    } else {
        let b = n.to_be_bytes();
        vec![mt | 27, b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]
    }
}

pub fn text(s: &str) -> Vec<u8> {
    let mut v = head(3, s.len() as u64);
    v.extend_from_slice(s.as_bytes());
    v
}

pub fn bytes(b: &[u8]) -> Vec<u8> {
    let mut v = head(2, b.len() as u64);
    v.extend_from_slice(b);
    v
}

pub fn uint(n: u64) -> Vec<u8> {
    head(0, n)
}

pub fn negint(n: i64) -> Vec<u8> {
    head(1, (-1 - n) as u64)
}

pub fn f64v(f: f64) -> Vec<u8> {
    let mut v = vec![0xFB];
    v.extend_from_slice(&f.to_be_bytes());
    v
}

pub fn f32v(f: f32) -> Vec<u8> {
    let mut v = vec![0xFA];
    v.extend_from_slice(&f.to_be_bytes());
    v
}

pub fn f16bits(bits: u16) -> Vec<u8> {
    let mut v = vec![0xF9];
    v.extend_from_slice(&bits.to_be_bytes());
    v
}

pub fn boolv(b: bool) -> Vec<u8> {
    vec![if b { 0xF5 } else { 0xF4 }]
}

pub fn nullv() -> Vec<u8> {
    vec![0xF6]
}

pub fn array(items: &[Vec<u8>]) -> Vec<u8> {
    let mut v = head(4, items.len() as u64);
    for i in items {
        v.extend_from_slice(i);
    }
    v
}

pub fn map(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut v = head(5, entries.len() as u64);
    for (k, val) in entries {
        v.extend_from_slice(&text(k));
        v.extend_from_slice(val);
    }
    v
}

pub fn preset(meta_json: &str, cbor: &[u8]) -> Vec<u8> {
    preset_raw(meta_json, cbor, cbor.len() as u32, 2)
}

/// Container builder with overridable declared size / encoding (guard tests).
pub fn preset_raw(meta_json: &str, cbor: &[u8], declared: u32, enc: u32) -> Vec<u8> {
    let payload = ruzstd::encoding::compress_to_vec(
        cbor,
        ruzstd::encoding::CompressionLevel::Uncompressed,
    );
    let mut v = b"XferJson\x00".to_vec();
    v.extend_from_slice(&(meta_json.len() as u64).to_le_bytes());
    v.extend_from_slice(meta_json.as_bytes());
    v.extend_from_slice(&declared.to_le_bytes());
    v.extend_from_slice(&enc.to_le_bytes());
    v.extend_from_slice(&payload);
    v
}
