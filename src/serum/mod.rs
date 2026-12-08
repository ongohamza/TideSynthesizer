//! Read-only Serum 2 `.SerumPreset` parser (program phase P1).
//!
//! Container: `XferJson\0` + u64le JSON-metadata length + JSON metadata +
//! u32le uncompressed CBOR size + u32le encoding (2 = zstd) + zstd frame of
//! CBOR. The CBOR payload is a flat module map; each module's `plainParams`
//! holds only non-default values in real units ("default" sentinel = all
//! defaults). See docs/serum2-parity-inventory.md + src/serum/vendor/NOTICE.md.

use std::collections::BTreeMap;

pub mod paths;
pub use paths::{normalize_rel_path, sfz_sample_refs};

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
    Null,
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
    cbor_budget(&buf)?;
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

/// Linear pre-scan budget: bound IR node count and nesting depth BEFORE
/// deserialization (a small compressed payload can otherwise amplify into
/// gigabytes of Value/PVal nodes). Serum writes definite-length CBOR only;
/// indefinite forms and break codes are rejected. Stops after the first
/// top-level value (trailing bytes stay lenient, matching ciborium).
fn cbor_budget(buf: &[u8]) -> Result<(), SerumError> {
    const MAX_ITEMS: usize = 1_000_000;
    const MAX_DEPTH: usize = 64;
    let mut pos = 0usize;
    let mut items = 0usize;
    let mut stack: Vec<u64> = Vec::new();
    loop {
        while stack.last() == Some(&0) {
            stack.pop();
        }
        if stack.is_empty() && items > 0 {
            return Ok(());
        }
        if pos >= buf.len() {
            return Err(SerumError::Cbor);
        }
        if let Some(top) = stack.last_mut() {
            *top -= 1;
        }
        items += 1;
        if items > MAX_ITEMS {
            return Err(SerumError::TooLarge);
        }
        let b = buf[pos];
        pos += 1;
        let mt = b >> 5;
        let ai = b & 31;
        if mt == 7 {
            let skip = match ai {
                20..=22 => 0,
                25 => 2,
                26 => 4,
                27 => 8,
                _ => return Err(SerumError::Cbor),
            };
            if buf.len() - pos < skip {
                return Err(SerumError::Cbor);
            }
            pos += skip;
            continue;
        }
        if ai == 31 {
            return Err(SerumError::Cbor);
        }
        let n: u64 = match ai {
            0..=23 => ai as u64,
            24 => {
                if pos >= buf.len() {
                    return Err(SerumError::Cbor);
                }
                let v = buf[pos] as u64;
                pos += 1;
                v
            }
            25 | 26 | 27 => {
                let w = match ai {
                    25 => 2,
                    26 => 4,
                    _ => 8,
                };
                if buf.len() - pos < w {
                    return Err(SerumError::Cbor);
                }
                let mut tmp = [0u8; 8];
                tmp[8 - w..].copy_from_slice(&buf[pos..pos + w]);
                pos += w;
                u64::from_be_bytes(tmp)
            }
            _ => return Err(SerumError::Cbor),
        };
        match mt {
            0 | 1 => {}
            2 | 3 => {
                if n > (buf.len() - pos) as u64 {
                    return Err(SerumError::Cbor);
                }
                pos += n as usize;
            }
            4 | 5 | 6 => {
                if stack.len() >= MAX_DEPTH {
                    return Err(SerumError::TooLarge);
                }
                let children = match mt {
                    4 => n,
                    5 => n.saturating_mul(2),
                    _ => 1,
                };
                stack.push(children);
            }
            _ => return Err(SerumError::Cbor),
        }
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
        ciborium::Value::Null => PVal::Null,
        _ => return Err(SerumError::Cbor),
    })
}

impl Module {
    pub fn f32(&self, key: &str, default: f32) -> f32 {
        match self.plain.get(key) {
            Some(PVal::Float(f)) => *f as f32,
            Some(PVal::Int(i)) => *i as f32,
            _ => self.vendored_f64(key).map(|v| v as f32).unwrap_or(default),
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

    /// Vendored default lookup (src/serum/defaults.json, MIT — see
    /// vendor/NOTICE.md "Schema + accessor contract"): scalar entry → value;
    /// rich object → `default_stored`; Env per-instance maps keyed Env1..Env4
    /// selected by module instance (Env0→Env1). Absent → None (caller default).
    fn vendored_f64(&self, key: &str) -> Option<f64> {
        let kind = self.name.trim_end_matches(|c: char| c.is_ascii_digit());
        let entry = defaults().get("module_defaults")?.get(kind)?.get(key)?;
        let stored = if entry.is_object() {
            entry.get("default_stored")?
        } else {
            entry
        };
        if stored.is_object() {
            let inst: u32 = self
                .name
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .parse()
                .unwrap_or(0);
            stored.get(format!("{kind}{}", inst + 1))?.as_f64()
        } else {
            stored.as_f64()
        }
    }
}

fn defaults() -> &'static serde_json::Value {
    static D: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        serde_json::from_str(include_str!("defaults.json")).expect("vendored defaults.json")
    })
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

    fn meta() -> &'static str {
        r#"{"fileType":"SerumPreset","presetName":"T"}"#
    }

    #[test]
    fn ir_value_kinds() {
        let plain = fixtures::map(&[
            ("h", fixtures::f16bits(0x3C00)),
            ("f", fixtures::f32v(1.5)),
            ("d", fixtures::f64v(0.5)),
            ("i", fixtures::uint(7)),
            ("n", fixtures::negint(-3)),
            ("b", fixtures::boolv(true)),
            ("t", fixtures::text("hi")),
            ("y", fixtures::bytes(&[1, 2, 3])),
            ("l", fixtures::array(&[fixtures::uint(1), fixtures::text("a")])),
            ("m", fixtures::map(&[("k", fixtures::uint(2))])),
        ]);
        let cbor = fixtures::map(&[("M0", fixtures::map(&[("plainParams", plain)]))]);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        let m = &p.modules["M0"];
        assert_eq!(m.plain["h"], PVal::Float(1.0));
        assert_eq!(m.plain["f"], PVal::Float(1.5));
        assert_eq!(m.plain["d"], PVal::Float(0.5));
        assert_eq!(m.plain["i"], PVal::Int(7));
        assert_eq!(m.plain["n"], PVal::Int(-3));
        assert_eq!(m.plain["b"], PVal::Bool(true));
        assert_eq!(m.plain["t"], PVal::Text("hi".into()));
        assert_eq!(m.plain["y"], PVal::Bytes(vec![1, 2, 3]));
        assert_eq!(
            m.plain["l"],
            PVal::List(vec![PVal::Int(1), PVal::Text("a".into())])
        );
        assert_eq!(
            m.plain["m"],
            PVal::Map(BTreeMap::from([("k".to_string(), PVal::Int(2))]))
        );
    }

    #[test]
    fn default_sentinel_yields_empty_plain() {
        let cbor = fixtures::map(&[(
            "Arp0",
            fixtures::map(&[
                ("plainParams", fixtures::text("default")),
                ("activeClip", fixtures::uint(0)),
            ]),
        )]);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        let m = &p.modules["Arp0"];
        assert!(m.plain.is_empty());
        assert_eq!(m.extra["activeClip"], PVal::Int(0));
    }

    #[test]
    fn fx_rack_list_preserved() {
        let eq = fixtures::map(&[
            ("type", fixtures::uint(7)),
            (
                "FXEQ",
                fixtures::map(&[(
                    "plainParams",
                    fixtures::map(&[("kParamGain1", fixtures::f64v(-3.0))]),
                )]),
            ),
        ]);
        let dist = fixtures::map(&[
            ("type", fixtures::uint(0)),
            (
                "FXDistortion",
                fixtures::map(&[("plainParams", fixtures::text("default"))]),
            ),
        ]);
        let cbor = fixtures::map(&[(
            "FXRack0",
            fixtures::map(&[
                ("FX", fixtures::array(&[eq, dist])),
                ("displayName", fixtures::text("")),
            ]),
        )]);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        let m = &p.modules["FXRack0"];
        let fx = match &m.extra["FX"] {
            PVal::List(l) => l,
            _ => panic!("FX not a list"),
        };
        assert_eq!(fx.len(), 2);
        let first = match &fx[0] {
            PVal::Map(mm) => mm,
            _ => panic!("fx[0] not a map"),
        };
        assert_eq!(first["type"], PVal::Int(7));
        let eqm = match &first["FXEQ"] {
            PVal::Map(mm) => mm,
            _ => panic!("FXEQ not a map"),
        };
        let pp = match &eqm["plainParams"] {
            PVal::Map(mm) => mm,
            _ => panic!("plainParams not a map"),
        };
        assert_eq!(pp["kParamGain1"], PVal::Float(-3.0));
        let second = match &fx[1] {
            PVal::Map(mm) => mm,
            _ => panic!("fx[1] not a map"),
        };
        assert_eq!(second["type"], PVal::Int(0));
    }

    #[test]
    fn curve_data_arrays() {
        let curve = fixtures::map(&[
            ("numPoints", fixtures::uint(2)),
            ("xVals", fixtures::array(&[fixtures::f64v(0.0), fixtures::f64v(1.0)])),
            ("yVals", fixtures::array(&[fixtures::f64v(1.0), fixtures::f64v(0.0)])),
            ("curveVals", fixtures::array(&[fixtures::f64v(0.5), fixtures::f64v(0.5)])),
        ]);
        let cbor = fixtures::map(&[(
            "LFO0",
            fixtures::map(&[("curveData", curve), ("plainParams", fixtures::text("default"))]),
        )]);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        let m = &p.modules["LFO0"];
        let cd = match &m.extra["curveData"] {
            PVal::Map(mm) => mm,
            _ => panic!("curveData not a map"),
        };
        assert_eq!(cd["numPoints"], PVal::Int(2));
        assert_eq!(
            cd["xVals"],
            PVal::List(vec![PVal::Float(0.0), PVal::Float(1.0)])
        );
        assert_eq!(
            cd["yVals"],
            PVal::List(vec![PVal::Float(1.0), PVal::Float(0.0)])
        );
        assert!(m.plain.is_empty());
    }

    fn minimal_cbor() -> Vec<u8> {
        fixtures::map(&[(
            "Env0",
            fixtures::map(&[(
                "plainParams",
                fixtures::map(&[("kParamAttack", fixtures::f64v(0.5))]),
            )]),
        )])
    }

    #[test]
    fn rejects_bad_magic() {
        assert_eq!(parse(b"").unwrap_err(), SerumError::Magic);
        assert_eq!(parse(b"NOTXFER\x00\x00").unwrap_err(), SerumError::Magic);
    }

    #[test]
    fn rejects_truncated_json() {
        let cbor = minimal_cbor();
        let mut b = fixtures::preset(meta(), &cbor);
        b.truncate(20);
        assert_eq!(parse(&b).unwrap_err(), SerumError::Json);
        let bad = fixtures::preset("not json", &cbor);
        assert_eq!(parse(&bad).unwrap_err(), SerumError::Json);
    }

    #[test]
    fn rejects_lying_uncompressed_size() {
        let cbor = minimal_cbor();
        let smaller = fixtures::preset_raw(meta(), &cbor, (cbor.len() - 1) as u32, 2);
        assert_eq!(parse(&smaller).unwrap_err(), SerumError::Size);
        let larger = fixtures::preset_raw(meta(), &cbor, (cbor.len() + 1) as u32, 2);
        assert_eq!(parse(&larger).unwrap_err(), SerumError::Size);
    }

    #[test]
    fn rejects_unknown_encoding() {
        let cbor = minimal_cbor();
        let b = fixtures::preset_raw(meta(), &cbor, cbor.len() as u32, 3);
        assert_eq!(parse(&b).unwrap_err(), SerumError::Encoding);
    }

    #[test]
    fn rejects_truncated_zstd() {
        let cbor = minimal_cbor();
        let mut b = fixtures::preset(meta(), &cbor);
        let n = b.len();
        b.truncate(n - 5);
        assert_eq!(parse(&b).unwrap_err(), SerumError::Zstd);
    }

    #[test]
    fn rejects_oversized_json() {
        let cbor = minimal_cbor();
        let mut b = fixtures::preset(meta(), &cbor);
        b[9..17].copy_from_slice(&(17u64 * 1024 * 1024).to_le_bytes());
        assert_eq!(parse(&b).unwrap_err(), SerumError::TooLarge);
    }

    #[test]
    fn rejects_oversized_cbor() {
        let cbor = minimal_cbor();
        let b = fixtures::preset_raw(meta(), &cbor, 65 * 1024 * 1024, 2);
        assert_eq!(parse(&b).unwrap_err(), SerumError::TooLarge);
    }

    #[test]
    fn rejects_truncated_cbor() {
        let cbor = minimal_cbor();
        let cut = &cbor[..cbor.len() - 2];
        let b = fixtures::preset(meta(), cut);
        assert_eq!(parse(&b).unwrap_err(), SerumError::Cbor);
    }

    #[test]
    fn rejects_ir_amplification_bomb() {
        let mut cbor = vec![0x9A];
        cbor.extend_from_slice(&1_000_001u32.to_be_bytes());
        cbor.extend(std::iter::repeat(0x00).take(1_000_001));
        let b = fixtures::preset(meta(), &cbor);
        assert_eq!(parse(&b).unwrap_err(), SerumError::TooLarge);
    }

    #[test]
    fn rejects_excessive_nesting() {
        let mut cbor = Vec::new();
        for _ in 0..70 {
            cbor.push(0x81);
        }
        cbor.push(0x00);
        let b = fixtures::preset(meta(), &cbor);
        assert_eq!(parse(&b).unwrap_err(), SerumError::TooLarge);
    }

    #[test]
    fn rejects_integer_overflow() {
        let cbor = fixtures::map(&[(
            "M0",
            fixtures::map(&[(
                "plainParams",
                fixtures::map(&[("k", fixtures::uint(u64::MAX))]),
            )]),
        )]);
        assert_eq!(
            parse(&fixtures::preset(meta(), &cbor)).unwrap_err(),
            SerumError::Cbor
        );
    }

    #[test]
    fn rejects_declared_zero_with_payload() {
        let cbor = minimal_cbor();
        let b = fixtures::preset_raw(meta(), &cbor, 0, 2);
        assert_eq!(parse(&b).unwrap_err(), SerumError::Size);
    }

    #[test]
    fn rejects_empty_payload() {
        let b = fixtures::preset(meta(), &[]);
        assert_eq!(parse(&b).unwrap_err(), SerumError::Cbor);
    }

    #[test]
    fn rejects_non_text_map_key() {
        let cbor = vec![0xA1, 0x01, 0x00];
        assert_eq!(
            parse(&fixtures::preset(meta(), &cbor)).unwrap_err(),
            SerumError::Cbor
        );
    }

    #[test]
    fn rejects_wrong_type_plain_params() {
        let cbor = fixtures::map(&[(
            "M0",
            fixtures::map(&[("plainParams", fixtures::uint(5))]),
        )]);
        assert_eq!(
            parse(&fixtures::preset(meta(), &cbor)).unwrap_err(),
            SerumError::Cbor
        );
    }

    #[test]
    fn duplicate_module_keys_last_wins() {
        let e1 = fixtures::map(&[(
            "plainParams",
            fixtures::map(&[("k", fixtures::f64v(0.1))]),
        )]);
        let e2 = fixtures::map(&[(
            "plainParams",
            fixtures::map(&[("k", fixtures::f64v(0.9))]),
        )]);
        let mut cbor = vec![0xA2];
        cbor.extend(fixtures::text("Env0"));
        cbor.extend(e1);
        cbor.extend(fixtures::text("Env0"));
        cbor.extend(e2);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        assert_eq!(p.modules["Env0"].f32("k", 0.0), 0.9);
    }

    #[test]
    fn trailing_bytes_after_value_lenient() {
        let mut cbor = minimal_cbor();
        cbor.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
        let b = fixtures::preset(meta(), &cbor);
        assert!(parse(&b).is_ok());
    }

    #[test]
    fn null_values_preserved() {
        let cbor = fixtures::map(&[(
            "M0",
            fixtures::map(&[("plainParams", fixtures::text("default")), ("x", fixtures::nullv())]),
        )]);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        assert_eq!(p.modules["M0"].extra["x"], PVal::Null);
    }

    #[test]
    fn absent_key_uses_vendored_default() {
        let cbor = fixtures::map(&[(
            "Env0",
            fixtures::map(&[("plainParams", fixtures::text("default"))]),
        )]);
        let p = parse(&fixtures::preset(meta(), &cbor)).unwrap();
        let v = p.modules["Env0"].f32("kParamAttack", -1.0);
        assert!((v - 0.001).abs() < 1e-6, "Env1 attack default, got {v}");
        let cbor2 = fixtures::map(&[(
            "Env1",
            fixtures::map(&[("plainParams", fixtures::text("default"))]),
        )]);
        let p2 = parse(&fixtures::preset(meta(), &cbor2)).unwrap();
        let v2 = p2.modules["Env1"].f32("kParamAttack", -1.0);
        assert!(
            (v2 - 0.0005153632).abs() < 1e-7,
            "Env2 attack default differs, got {v2}"
        );
        assert_eq!(p.modules["Env0"].f32("kParamNoSuch", 42.0), 42.0);
    }

    #[test]
    #[ignore]
    fn parse_entire_local_corpus() {
        let root = std::env::var("TIDE_SERUM_ROOT").expect("TIDE_SERUM_ROOT not set");
        let factory = std::path::Path::new(&root).join("Presets").join("Factory");
        let mut count = 0u32;
        let mut fails: Vec<String> = Vec::new();
        let mut versions: std::collections::BTreeSet<String> = Default::default();
        fn visit(
            dir: &std::path::Path,
            count: &mut u32,
            fails: &mut Vec<String>,
            versions: &mut std::collections::BTreeSet<String>,
        ) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    visit(&p, count, fails, versions);
                } else if p.extension().map(|x| x == "SerumPreset").unwrap_or(false) {
                    let bytes = std::fs::read(&p).unwrap();
                    match parse(&bytes) {
                        Ok(sp) => {
                            *count += 1;
                            versions.insert(sp.meta.product_version.clone());
                        }
                        Err(err) => fails.push(format!("{}: {err:?}", p.display())),
                    }
                }
            }
        }
        visit(&factory, &mut count, &mut fails, &mut versions);
        assert!(fails.is_empty(), "parse failures: {fails:?}");
        assert_eq!(count, 626);
        let allowed: std::collections::BTreeSet<String> =
            ["2.0.11", "2.0.12", "2.0.13", "2.0.14", "2.0.15"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        assert!(versions.is_subset(&allowed), "versions: {versions:?}");
    }
}
