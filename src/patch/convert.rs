//! Serum 2 preset → Tide Patch v2 converter (Serum-2 parity P4).
//!
//! Best-effort mapping of the high-impact synthesis fields (oscillators A/B/C,
//! pitch, wavetable position + path, warp, unison, filter 1, amp envelope, LFO 1,
//! macros, the first 8 modulation routes, FX chorus/delay/reverb, arp). Every
//! feature Tide cannot yet represent is recorded in `coverage` (never silent):
//! sub/noise, filter 2, envs 2-4, LFOs 2-10, macros 5-8, mod slots 9-64, full FX
//! racks, voicing, and the sample/granular/spectral/multisample engines. Full
//! parity arrives in P5–P13; this makes the factory library playable now.

use std::collections::BTreeMap;

use crate::engine::osc::{OscBase, OscExtra};
use crate::serum::{PVal, SerumPreset};

use super::{ArpState, ContentRefs, PatchV2, Route, SoundParams, PATCH_SCHEMA_V2, SEED_BANK};

/// Map a Serum warp menu string to a Tide warp mode index (best-effort).
fn warp_mode(menu: &str) -> u8 {
    match menu {
        "kBendPos" => 1,
        "kBendNeg" => 2,
        "kBendPosNeg" => 3,
        "kPWM" => 4,
        "kSync" => 5,
        "kASYMPos" | "kASYMNeg" | "kASYMPosNeg" => 6,
        "kMirror" => 7,
        "kLinFold" | "kSinFold" => 8,
        "kDistTube" | "kDistSoftSat" | "kDistHardClip" | "kDistSoftClip" | "kDistDiode1"
        | "kDistDiode2" | "kDistAsym" | "kDistRectify" | "kDistSineShaper" | "kDistStompBox"
        | "kDistTapeSat" | "kDistZeroSquare" => 9,
        "kFM_OSC" | "kFM_OSC2" | "kFM_SUB" | "kFM_NOISE" | "kFM_FIL1" | "kFM_FIL2" | "kFMX_OSC"
        | "kFMP_OSC" => 10,
        "kAM_OSC" | "kAM_OSC2" | "kAM_SUB" | "kAM_NOISE" => 11,
        "kRM_OSC" | "kRM_OSC2" | "kRM_SUB" | "kRM_NOISE" => 12,
        _ => 0, // Off / unknown (PD, Remap, Quantize, Flip, Filter, Odd/Even → P3 long tail)
    }
}

/// Map a Serum filter type string to the nearest Tide FilterMode (0..4).
fn filter_mode(ty: &str) -> u8 {
    if ty.starts_with("MgL") || ty.starts_with("Ladder") || ty.starts_with("Dirty") || ty.starts_with('L') {
        if ty.contains("24") { 2 } else { 1 } // LP24 / LP12
    } else if ty.starts_with('H') {
        3 // HP12
    } else if ty.starts_with('B') || ty.starts_with("Band") {
        4 // BP12
    } else {
        1 // default LP12
    }
}

fn nested<'a>(m: &'a crate::serum::Module, key: &str) -> Option<&'a BTreeMap<String, PVal>> {
    match m.extra.get(key) {
        Some(PVal::Map(mm)) => Some(mm),
        _ => None,
    }
}

fn mf(map: &BTreeMap<String, PVal>, key: &str, def: f32) -> f32 {
    match map.get(key) {
        Some(PVal::Float(f)) => *f as f32,
        Some(PVal::Int(i)) => *i as f32,
        _ => def,
    }
}

fn mtext<'a>(map: &'a BTreeMap<String, PVal>, key: &str) -> Option<&'a str> {
    match map.get(key) {
        Some(PVal::Text(s)) => Some(s),
        _ => None,
    }
}

/// Convert a Serum preset to a Tide Patch v2 (best-effort) with coverage notes.
pub fn serum_to_patchv2(sp: &SerumPreset, category: &str) -> PatchV2 {
    let mut p = PatchV2::default();
    p.schema = PATCH_SCHEMA_V2;
    p.id = sp.meta.name.to_lowercase().replace(' ', "-");
    p.name = sp.meta.name.clone();
    p.tags = sp.meta.tags.clone();
    p.bank_id = SEED_BANK.into();
    p.category = category.to_string();
    p.author = sp.meta.author.clone();
    let mut cov: Vec<String> = Vec::new();
    let mut params = SoundParams::default();
    let mut oscx = [OscExtra::default(); 4];
    let mut osc_wt = [String::new(), String::new(), String::new(), String::new()];
    let mut osc_c = OscBase::default();
    let mut wt_paths: Vec<String> = Vec::new();

    // Oscillators A/B/C (Serum 0/1/2). D stays off.
    for i in 0..3 {
        let Some(om) = sp.modules.get(&format!("Oscillator{i}")) else { continue };
        let ty = om.text("kParamType").unwrap_or("kOsc_Wavetable");
        let enable = om.f32("kParamEnable", 1.0) > 0.5;
        let wt = nested(om, &format!("WTOsc{i}"));
        let wt_plain: Option<&BTreeMap<String, PVal>> = wt.and_then(|w| match w.get("plainParams") {
            Some(PVal::Map(pp)) => Some(pp),
            _ => None,
        });
        let path = wt.and_then(|w| mtext(w, "relativePathToWT")).unwrap_or("");
        let is_wt = ty == "kOsc_Wavetable" && !path.is_empty();
        if !is_wt {
            if ty != "kOsc_Wavetable" {
                cov.push(format!("osc {} engine {} (P11/P12/P13)", i + 1, ty));
            }
            // non-WT or missing table: leave this osc off (best-effort)
            match i {
                0 => params.a_on = false,
                1 => params.b_on = false,
                _ => osc_c.on = false,
            }
            continue;
        }
        let oct = om.f32("kParamOctave", 0.0);
        let semi = om.f32("kParamPitch", 0.0);
        let fine = om.f32("kParamFine", 0.0);
        let gain_db = om.f32("kParamVolume", 0.0);
        let gain = 10.0f32.powf(gain_db / 20.0).clamp(0.0, 2.0);
        let uni = om.f32("kParamUnison", 1.0).clamp(1.0, 16.0) as u8;
        let pan = om.f32("kParamPan", 0.0);
        let detune_wid = om.f32("kParamDetuneWid", 0.0);
        let (pos, warp, wmenu, warp2, wmenu2, phase, rphase) = match wt_plain {
            Some(pp) => (
                mf(pp, "kParamTablePos", 0.5),
                mf(pp, "kParamWarp", 0.0),
                mtext(pp, "kParamWarpMenu").unwrap_or("").to_string(),
                mf(pp, "kParamWarp2", 0.0),
                mtext(pp, "kParamWarpMenu2").unwrap_or("").to_string(),
                mf(pp, "kParamInitialPhase", 0.0) / 360.0,
                mf(pp, "kParamRandomPhase", 0.0) > 0.5,
            ),
            None => (0.5, 0.0, String::new(), 0.0, String::new(), 0.0, false),
        };
        let wm = warp_mode(&wmenu);
        let wm2 = warp_mode(&wmenu2);
        if !wmenu.is_empty() && wm == 0 { cov.push(format!("osc {} warp {} (P3 tail)", i + 1, wmenu)); }
        let extra = OscExtra {
            warp_mode: wm, unison_mode: 0, stack: 0, width: 0.8,
            detune: detune_wid.clamp(0.0, 100.0), blend: 0.75,
            phase: phase.clamp(0.0, 1.0), pan: pan.clamp(-1.0, 1.0),
            random_phase: rphase, warp2_mode: wm2, warp2: warp2.clamp(0.0, 1.0),
        };
        oscx[i] = extra;
        osc_wt[i] = path.to_string();
        if !wt_paths.contains(&path.to_string()) { wt_paths.push(path.to_string()); }
        match i {
            0 => {
                params.a_on = enable; params.a_oct = oct; params.a_semi = semi; params.a_fine = fine;
                params.a_warp = warp.clamp(0.0, 1.0); params.a_uni = uni; params.a_gain = gain;
                params.shape = pos.clamp(0.0, 1.0);
            }
            1 => {
                params.b_on = enable; params.b_oct = oct; params.b_semi = semi; params.b_fine = fine;
                params.b_warp = warp.clamp(0.0, 1.0); params.b_uni = uni; params.b_gain = gain;
                params.b_position = pos.clamp(0.0, 1.0);
            }
            _ => {
                osc_c = OscBase { on: enable, oct, semi, fine, bank: 0, pos: pos.clamp(0.0, 1.0), warp: warp.clamp(0.0, 1.0), unison: uni, gain };
            }
        }
    }
    // Sub / noise oscillators (Serum 3/4) — not yet implemented.
    if sp.modules.contains_key("Oscillator3") { cov.push("noise oscillator (P10)".into()); }
    if sp.modules.contains_key("Oscillator4") { cov.push("sub oscillator (P10)".into()); }

    // Filter 1 (VoiceFilter0). Filter 2 → coverage.
    if let Some(vf) = sp.modules.get("VoiceFilter0") {
        let freq = vf.f32("kParamFreq", 0.5);
        let cutoff = (8.18 * 2697.0f32.powf(freq)).clamp(80.0, 18000.0);
        params.tone = cutoff;
        params.filter_resonance = (vf.f32("kParamReso", 0.0) / 100.0).clamp(0.0, 1.0);
        params.filter_mode = filter_mode(vf.text("kParamType").unwrap_or("MgL12"));
        params.filter_drive = (vf.f32("kParamDrive", 0.0) / 24.0).clamp(0.0, 1.0) * 24.0;
        params.filter_mix = 1.0;
        if vf.text("kParamType").map(|t| !t.starts_with("MgL") && !t.starts_with('L') && !t.starts_with('H') && !t.starts_with('B')).unwrap_or(false) {
            cov.push(format!("filter type {} approximated (P6)", vf.text("kParamType").unwrap_or("")));
        }
    }
    if let Some(vf1) = sp.modules.get("VoiceFilter1") {
        if !vf1.plain.is_empty() { cov.push("filter 2 (P6)".into()); }
    }

    // Amp envelope (Env0). Envs 1-3 → coverage.
    if let Some(e0) = sp.modules.get("Env0") {
        params.attack = (e0.f32("kParamAttack", 0.001) * 1000.0).clamp(1.0, 500.0);
        params.env_decay = (e0.f32("kParamDecay", 0.0) * 1000.0).clamp(0.0, 2000.0);
        params.env_sustain = e0.f32("kParamSustain", 1.0).clamp(0.0, 1.0);
        params.release = (e0.f32("kParamRelease", 0.18) * 1000.0).clamp(5.0, 1500.0);
    }
    for i in 1..4 {
        if let Some(e) = sp.modules.get(&format!("Env{i}")) {
            if !e.plain.is_empty() { cov.push(format!("env {} (P5)", i + 1)); }
        }
    }

    // LFO 1 (LFO0). LFOs 1-9 → coverage.
    if let Some(l0) = sp.modules.get("LFO0") {
        params.lfo_hz = l0.f32("kParamRate", 1.0).clamp(0.01, 20.0);
        params.lfo_sync = l0.f32("kParamBeatSync", 0.0) > 0.5;
        params.lfo_on = true;
    }
    for i in 1..10 {
        if let Some(l) = sp.modules.get(&format!("LFO{i}")) {
            if !l.plain.is_empty() { cov.push(format!("LFO {} (P5)", i + 1)); }
        }
    }

    // Macros 0-3 → Tide's 4 fixed macros (best-effort). 4-7 → coverage.
    let macro_fields = ["macro_motion", "macro_tone", "macro_space", "macro_texture"];
    for i in 0..8 {
        if let Some(m) = sp.modules.get(&format!("Macro{i}")) {
            let v = (m.f32("kParamValue", 0.0) / 100.0).clamp(0.0, 1.0);
            if i < 4 {
                match macro_fields[i] {
                    "macro_motion" => params.macro_motion = v,
                    "macro_tone" => params.macro_tone = v,
                    "macro_space" => params.macro_space = v,
                    _ => params.macro_texture = v,
                }
            } else {
                cov.push(format!("macro {} (P5)", i + 1));
            }
        }
    }
    cov.push("macros are fixed-function approximations (P5 assignable)".into());

    // Modulation routes: first 8 mappable slots. Rest → coverage.
    let mut routes = [Route::default(); 8];
    let mut ri = 0;
    let mut dropped_slots = 0;
    for i in 0..64 {
        let Some(ms) = sp.modules.get(&format!("ModSlot{i}")) else { continue };
        let src = match ms.extra.get("source") {
            Some(PVal::List(l)) if !l.is_empty() => match l[0] { PVal::Int(s) => s, PVal::Float(f) => f as i64, _ => 0 },
            _ => 0,
        };
        if src == 0 { continue; }
        let dest_mod = ms.text("destModuleTypeString").unwrap_or("");
        let dest_param = ms.text("destModuleParamName").unwrap_or("");
        let amount = (ms.f32("kParamAmount", 0.0) / 100.0).clamp(-1.0, 1.0);
        let tsrc: Option<u8> = match src {
            6 => Some(0),                  // LFO1
            1 => Some(5),                  // ModWheel
            25 => Some(1), 26 => Some(2), 27 => Some(3), 28 => Some(4), // macros 1-4
            _ => None,
        };
        let tdst: Option<u8> = match (dest_mod, dest_param) {
            ("VoiceFilter", "kParamFreq") => Some(6),   // Cutoff
            ("VoiceFilter", "kParamReso") => Some(7),   // Res
            ("Oscillator", "kParamVolume") => Some(4),  // AGain (approx)
            ("WTOsc", "kParamTablePos") => Some(0),     // APos
            ("WTOsc", "kParamWarp") => Some(2),         // AWarp
            _ => None,
        };
        if let (Some(s), Some(d)) = (tsrc, tdst) {
            if ri < 8 {
                routes[ri] = Route { enabled: true, source: s, dest: d, depth: amount };
                ri += 1;
            } else { dropped_slots += 1; }
        } else {
            dropped_slots += 1;
        }
    }
    if dropped_slots > 0 { cov.push(format!("{dropped_slots} mod routes unmapped (P5 full matrix)")); }

    // FX: chorus/delay/reverb best-effort from the racks; rest → coverage.
    let mut fx_other = 0;
    for r in 0..3 {
        if let Some(rack) = sp.modules.get(&format!("FXRack{r}")) {
            if let Some(PVal::List(fxs)) = rack.extra.get("FX") {
                for fx in fxs {
                    if let PVal::Map(fm) = fx {
                        for key in fm.keys() {
                            match key.as_str() {
                                "FXChorus" => { params.chorus_on = true; }
                                "FXDelay" => { params.delay_on = true; }
                                "FXReverb" | "FXConv" => { params.reverb_on = true; }
                                k if k.starts_with("FX") => { fx_other += 1; }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
    if fx_other > 0 { cov.push(format!("{fx_other} FX units (P7-P9 racks)")); }

    // Arp.
    if let Some(arp) = sp.modules.get("Arp0") {
        if arp.f32("kParamEnabled", 0.0) > 0.5 {
            p.arp = ArpState { on: true, ..Default::default() };
        }
    }

    // Global master volume + voicing coverage.
    if let Some(g) = sp.modules.get("Global0") {
        params.level = g.f32("kParamMasterVolume", 0.6).clamp(0.0, 1.0);
        if g.f32("kParamMonoToggle", 0.0) > 0.5 { cov.push("mono/legato voicing (P10)".into()); }
        if g.f32("kParamPolyCount", 8.0) != 8.0 { cov.push("polyphony count (P10)".into()); }
    }

    params.sanitize();
    p.params = params;
    p.oscx = oscx;
    p.osc_c = osc_c;
    p.osc_d = OscBase::default();
    p.routes = routes;
    p.osc_wt = osc_wt;
    p.content = ContentRefs { wavetables: wt_paths, ..Default::default() };
    p.coverage = cov;
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serum::{Module, PresetMeta};

    fn preset_with(mods: Vec<(&str, Module)>) -> SerumPreset {
        let mut modules = BTreeMap::new();
        for (k, m) in mods { modules.insert(k.to_string(), m); }
        SerumPreset {
            meta: PresetMeta { name: "Test".into(), author: "A".into(), tags: vec!["Poly".into()], product_version: "2.0.11".into(), raw: serde_json::Value::Null },
            modules,
            top: BTreeMap::new(),
        }
    }

    fn module(plain: Vec<(&str, PVal)>, extra: Vec<(&str, PVal)>) -> Module {
        Module {
            name: String::new(),
            plain: plain.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            extra: extra.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        }
    }

    fn wt_mod(path: &str, pos: f32) -> PVal {
        PVal::Map(BTreeMap::from([
            ("relativePathToWT".to_string(), PVal::Text(path.into())),
            ("plainParams".to_string(), PVal::Map(BTreeMap::from([
                ("kParamTablePos".to_string(), PVal::Float(pos as f64)),
            ]))),
        ]))
    }

    #[test]
    fn convert_maps_osc_pitch_pos_wt() {
        let om = module(
            vec![("kParamOctave", PVal::Float(-1.0)), ("kParamPitch", PVal::Float(4.0)), ("kParamVolume", PVal::Float(0.0))],
            vec![("WTOsc0", wt_mod("S2 Tables/Digital/Basic OPL.wav", 0.3))],
        );
        let sp = preset_with(vec![("Oscillator0", om)]);
        let p = serum_to_patchv2(&sp, "Bass");
        assert!(p.params.a_on);
        assert_eq!(p.params.a_oct, -1.0);
        assert_eq!(p.params.a_semi, 4.0);
        assert!((p.params.shape - 0.3).abs() < 1e-6);
        assert_eq!(p.osc_wt[0], "S2 Tables/Digital/Basic OPL.wav");
        assert_eq!(p.content.wavetables.len(), 1);
        assert_eq!(p.category, "Bass");
    }

    #[test]
    fn convert_maps_filter_env_macros() {
        let vf = module(vec![("kParamFreq", PVal::Float(0.314)), ("kParamReso", PVal::Float(20.0)), ("kParamType", PVal::Text("MgL24".into()))], vec![]);
        let e0 = module(vec![("kParamAttack", PVal::Float(0.002)), ("kParamDecay", PVal::Float(1.0)), ("kParamRelease", PVal::Float(1.5))], vec![]);
        let m0 = module(vec![("kParamValue", PVal::Float(50.0))], vec![]);
        let sp = preset_with(vec![("VoiceFilter0", vf), ("Env0", e0), ("Macro0", m0)]);
        let p = serum_to_patchv2(&sp, "Bass");
        assert!(p.params.tone > 80.0 && p.params.tone < 18000.0);
        assert!((p.params.filter_resonance - 0.2).abs() < 1e-6);
        assert_eq!(p.params.filter_mode, 2); // MgL24 -> LP24
        assert!((p.params.attack - 2.0).abs() < 0.1);
        assert!((p.params.release - 1500.0).abs() < 1.0);
        assert!((p.params.macro_motion - 0.5).abs() < 1e-6);
    }

    #[test]
    fn convert_coverage_lists_dropped_features() {
        let o3 = module(vec![("kParamEnable", PVal::Float(1.0))], vec![]);
        let o4 = module(vec![("kParamVolume", PVal::Float(0.0))], vec![]);
        let e1 = module(vec![("kParamAttack", PVal::Float(0.01))], vec![]);
        let g = module(vec![("kParamMonoToggle", PVal::Float(1.0))], vec![]);
        let sp = preset_with(vec![("Oscillator3", o3), ("Oscillator4", o4), ("Env1", e1), ("Global0", g)]);
        let p = serum_to_patchv2(&sp, "Pad");
        let joined = p.coverage.join("|");
        assert!(joined.contains("noise oscillator"));
        assert!(joined.contains("sub oscillator"));
        assert!(joined.contains("env 2"));
        assert!(joined.contains("mono/legato"));
    }

    #[test]
    fn convert_non_wt_engine_noted_and_off() {
        let om = module(vec![("kParamType", PVal::Text("kOsc_Sample".into())), ("kParamEnable", PVal::Float(1.0))], vec![]);
        let sp = preset_with(vec![("Oscillator0", om)]);
        let p = serum_to_patchv2(&sp, "Drum");
        assert!(!p.params.a_on);
        assert!(p.coverage.join("|").contains("kOsc_Sample"));
    }

    /// Dev tool: convert the entire local Serum factory corpus to the embedded
    /// Tide bank. Run: TIDE_BUILD_BANK=1 TIDE_SERUM_ROOT=… cargo test … -- --ignored generate_serum_bank
    #[test]
    #[ignore]
    fn generate_serum_bank() {
        if std::env::var("TIDE_BUILD_BANK").is_err() {
            eprintln!("set TIDE_BUILD_BANK=1 to generate");
            return;
        }
        let root = std::env::var("TIDE_SERUM_ROOT").expect("TIDE_SERUM_ROOT");
        let factory = std::path::Path::new(&root).join("Presets").join("Factory");
        let mut presets: Vec<PatchV2> = Vec::new();
        let mut stack = vec![factory.clone()];
        let mut fails = 0;
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().map(|x| x == "SerumPreset").unwrap_or(false) {
                    let bytes = std::fs::read(&path).unwrap();
                    match crate::serum::parse(&bytes) {
                        Ok(sp) => {
                            let rel = path.strip_prefix(&factory).unwrap();
                            let category = rel.components().next()
                                .map(|c| c.as_os_str().to_string_lossy().to_string())
                                .unwrap_or_else(|| "Factory".into());
                            presets.push(serum_to_patchv2(&sp, &category));
                        }
                        Err(_) => fails += 1,
                    }
                }
            }
        }
        presets.sort_by(|a, b| a.name.cmp(&b.name));
        let bank = serde_json::json!({ "bank_id": "serum2-factory", "presets": presets });
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/factory/serum2/bank.json");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, serde_json::to_string(&bank).unwrap()).unwrap();
        eprintln!("wrote {} presets ({} parse fails) to {}", presets.len(), fails, out.display());
        assert_eq!(fails, 0);
        assert!(presets.len() >= 600);
    }
}
