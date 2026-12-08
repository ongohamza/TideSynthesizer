//! Read-only Serum 2 `.SerumPreset` parser (program phase P1).
//!
//! Container: `XferJson\0` + u64le JSON-metadata length + JSON metadata +
//! u32le uncompressed CBOR size + u32le encoding (2 = zstd) + zstd frame of
//! CBOR. The CBOR payload is a flat module map; each module's `plainParams`
//! holds only non-default values in real units ("default" sentinel = all
//! defaults). See docs/serum2-parity-inventory.md + src/serum/vendor/NOTICE.md.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerumError {
    Magic,
    Json,
    Size,
    Encoding,
    Zstd,
    Cbor,
    TooLarge,
}

#[derive(Debug, Clone)]
pub struct PresetMeta {
    pub name: String,
    pub author: String,
    pub tags: Vec<String>,
    pub product_version: String,
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PVal {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Bytes(Vec<u8>),
    List(Vec<PVal>),
    Map(BTreeMap<String, PVal>),
}

#[derive(Debug, Clone, Default)]
pub struct Module {
    pub name: String,
    pub plain: BTreeMap<String, PVal>,
    pub extra: BTreeMap<String, PVal>,
}

#[derive(Debug, Clone)]
pub struct SerumPreset {
    pub meta: PresetMeta,
    pub modules: BTreeMap<String, Module>,
    /// Non-map top-level CBOR entries (mpeEnabled, lockOversampling, tags, …).
    pub top: BTreeMap<String, PVal>,
}

const MAX_JSON: usize = 16 * 1024 * 1024;
const MAX_CBOR: usize = 64 * 1024 * 1024;

pub fn parse(bytes: &[u8]) -> Result<SerumPreset, SerumError> {
    if bytes.len() < 9 || &bytes[..9] != b"XferJson\x00" {
        return Err(SerumError::Magic);
    }
    if bytes.len() < 17 {
        return Err(SerumError::Json);
    }
    let jlen = u64::from_le_bytes(bytes[9..17].try_into().unwrap()) as usize;
    if jlen > MAX_JSON {
        return Err(SerumError::TooLarge);
    }
    let off = 17 + jlen;
    if bytes.len() < off + 8 {
        return Err(SerumError::Json);
    }
    let meta_raw: serde_json::Value =
        serde_json::from_slice(&bytes[17..off]).map_err(|_| SerumError::Json)?;
    let declared = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
    let enc = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
    if enc != 2 {
        return Err(SerumError::Encoding);
    }
    if declared > MAX_CBOR {
        return Err(SerumError::TooLarge);
    }
    let payload = &bytes[off + 8..];
    let mut decoder = ruzstd::decoding::FrameDecoder::new();
    let mut buf = vec![0u8; declared];
    let n = decoder
        .decode_all(payload, &mut buf)
        .map_err(|e| match e {
            ruzstd::decoding::errors::FrameDecoderError::TargetTooSmall => SerumError::Size,
            _ => SerumError::Zstd,
        })?;
    if n != declared {
        return Err(SerumError::Size);
    }
    let value: ciborium::Value = ciborium::from_reader(&buf[..]).map_err(|_| SerumError::Cbor)?;
    let entries = match value {
        ciborium::Value::Map(m) => m,
        _ => return Err(SerumError::Cbor),
    };
    let mut modules = BTreeMap::new();
    let mut top = BTreeMap::new();
    for (k, v) in entries {
        let key = text_key(k)?;
        match v {
            ciborium::Value::Map(fields) => {
                let mut module = Module {
                    name: key.clone(),
                    ..Default::default()
                };
                for (mk, mv) in fields {
                    let mkey = text_key(mk)?;
                    if mkey == "plainParams" {
                        match mv {
                            ciborium::Value::Text(ref s) if s == "default" => {}
                            ciborium::Value::Map(pm) => {
                                for (pk, pv) in pm {
                                    module.plain.insert(text_key(pk)?, to_pval(pv)?);
                                }
                            }
                            _ => return Err(SerumError::Cbor),
                        }
                    } else {
                        module.extra.insert(mkey, to_pval(mv)?);
                    }
                }
                modules.insert(key, module);
            }
            other => {
                top.insert(key, to_pval(other)?);
            }
        }
    }
    let str_field = |name: &str| {
        meta_raw
            .get(name)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let meta = PresetMeta {
        name: str_field("presetName"),
        author: str_field("presetAuthor"),
        tags: meta_raw
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        product_version: str_field("productVersion"),
        raw: meta_raw,
    };
    Ok(SerumPreset {
        meta,
        modules,
        top,
    })
}

fn text_key(k: ciborium::Value) -> Result<String, SerumError> {
    match k {
        ciborium::Value::Text(s) => Ok(s),
        _ => Err(SerumError::Cbor),
    }
}

fn to_pval(v: ciborium::Value) -> Result<PVal, SerumError> {
    Ok(match v {
        ciborium::Value::Integer(i) => PVal::Int(i64::try_from(i).map_err(|_| SerumError::Cbor)?),
        ciborium::Value::Float(f) => PVal::Float(f),
        ciborium::Value::Text(s) => PVal::Text(s),
        ciborium::Value::Bool(b) => PVal::Bool(b),
        ciborium::Value::Bytes(b) => PVal::Bytes(b),
        ciborium::Value::Array(a) => {
            PVal::List(a.into_iter().map(to_pval).collect::<Result<_, _>>()?)
        }
        ciborium::Value::Map(m) => {
            let mut out = BTreeMap::new();
            for (k, val) in m {
                out.insert(text_key(k)?, to_pval(val)?);
            }
            PVal::Map(out)
        }
        ciborium::Value::Tag(_, inner) => to_pval(*inner)?,
        _ => return Err(SerumError::Cbor),
    })
}

impl Module {
    pub fn f32(&self, key: &str, default: f32) -> f32 {
        match self.plain.get(key) {
            Some(PVal::Float(f)) => *f as f32,
            Some(PVal::Int(i)) => *i as f32,
            _ => default,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.plain.get(key) {
            Some(PVal::Text(s)) => Some(s),
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> Option<&[PVal]> {
        match self.plain.get(key) {
            Some(PVal::List(l)) => Some(l),
            _ => None,
        }
    }
}

#[cfg(test)]
mod fixtures;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_synthetic_preset() {
        let p = parse(fixtures::MINIMAL).unwrap();
        assert_eq!(p.meta.name, "T");
        assert_eq!(p.modules["Env0"].f32("kParamAttack", 0.0), 0.5);
    }
}
