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

/// Map a Serum filter type string to the nearest Tide FilterMode index.
fn filter_mode(ty: &str) -> u8 {
    use crate::filter::FilterMode as F;
    match ty {
        "MgL6" => F::MgL6 as u8,
        "MgL12" => F::MgL12 as u8,
        "MgL18" => F::MgL18 as u8,
        "MgL24" => F::MgL24 as u8,
        "LadderMg" => F::LadderMg as u8,
        "LadderAcid" => F::LadderAcid as u8,
        "LadderEMS" => F::LadderEMS as u8,
        "DirtyMg" => F::DirtyMg as u8,
        "L12" => F::L12 as u8,
        "L18" => F::L18 as u8,
        "L24" => F::L24 as u8,
        "H12" => F::H12 as u8,
        "H18" => F::H18 as u8,
        "H24" => F::H24 as u8,
        "B12" => F::B12 as u8,
        "B24" => F::B24 as u8,
        "HP12" => F::MultiHP12 as u8,
        "LH12" => F::MultiLH12 as u8,
        "LP12" => F::LP12 as u8,
        "LP24" => F::LP24 as u8,
        "BP12" => F::BP12 as u8,
        _ => {
            if ty.starts_with("MgL") || ty.starts_with("Ladder") || ty.starts_with("Dirty") { F::MgL24 as u8 }
            else if ty.starts_with('L') { F::L12 as u8 }
            else if ty.starts_with('H') { F::H12 as u8 }
            else if ty.starts_with('B') || ty.starts_with("Band") { F::B12 as u8 }
            else { F::MgL12 as u8 }
        }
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
    let mut osc_d = OscBase::default();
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
        // Canonical WT token is kOsc_WT (kOsc_Wavetable alias); absent = WT.
        let is_wt_type = ty == "kOsc_Wavetable" || ty == "kOsc_WT";
        let is_wt = is_wt_type && !path.is_empty();
        if !is_wt {
            // Detect a sample/granular/spectral/multisample engine even when
            // kParamType is absent (Serum omits defaults) so it is never silent.
            let engine = ["SampleOsc", "MultiSampleOsc", "GranularOsc", "SpectralOsc"]
                .iter()
                .find_map(|e| {
                    let m = nested(om, &format!("{e}{i}"))?;
                    let has_content = m.contains_key("samplePathRelative")
                        || m.contains_key("embedded_sfz")
                        || matches!(m.get("plainParams"), Some(PVal::Map(p)) if !p.is_empty());
                    if has_content { Some(*e) } else { None }
                });
            if let Some(e) = engine {
                let phase = match e { "SampleOsc" | "MultiSampleOsc" => "P11b playback", "GranularOsc" => "P12", _ => "P13" };
                cov.push(format!("osc {} {e} engine ({phase})", i + 1));
            } else if !is_wt_type {
                cov.push(format!("osc {} engine {} (P11/P12/P13)", i + 1, ty));
            } else if enable {
                cov.push(format!("osc {} wavetable missing/unresolved", i + 1));
            }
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
        // kParamVolume is dB-like (0 = unity; the 808 reference plays at vol 0).
        let gain_db = om.f32("kParamVolume", 0.0);
        let gain = 10.0f32.powf(gain_db / 20.0).clamp(0.0, 2.0);
        let uni = om.f32("kParamUnison", 1.0).clamp(1.0, 16.0) as u8;
        let pan = om.f32("kParamPan", 0.0);
        // kParamDetune stored = norm^2 (MIT-measured); Tide detune is 0..100 cents.
        let detune = om.f32("kParamDetune", 0.0).max(0.0).sqrt() * 100.0;
        if oct.abs() > 2.0 { cov.push(format!("osc {} octave {oct} clamped to ±2 (P10)", i + 1)); }
        let (pos, warp, wmenu, warp2, wmenu2, phase, rphase) = match wt_plain {
            Some(pp) => (
                // WT pos stored on a 1..256 scale (MIT law: stored = 1 + 255*norm).
                ((mf(pp, "kParamTablePos", 1.0) - 1.0) / 255.0).clamp(0.0, 1.0),
                mf(pp, "kParamWarp", 0.0),
                mtext(pp, "kParamWarpMenu").unwrap_or("").to_string(),
                mf(pp, "kParamWarp2", 0.0),
                mtext(pp, "kParamWarpMenu2").unwrap_or("").to_string(),
                mf(pp, "kParamInitialPhase", 0.0) / 360.0,
                mf(pp, "kParamRandomPhase", 0.0) > 0.5,
            ),
            None => (0.0, 0.0, String::new(), 0.0, String::new(), 0.0, false),
        };
        let wm = warp_mode(&wmenu);
        let wm2 = warp_mode(&wmenu2);
        if !wmenu.is_empty() && wm == 0 { cov.push(format!("osc {} warp {} (P3 tail)", i + 1, wmenu)); }
        let extra = OscExtra {
            warp_mode: wm, unison_mode: 0, stack: 0, width: 0.8,
            detune: detune.clamp(0.0, 100.0), blend: 0.75,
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
                params.shape = pos;
            }
            1 => {
                params.b_on = enable; params.b_oct = oct; params.b_semi = semi; params.b_fine = fine;
                params.b_warp = warp.clamp(0.0, 1.0); params.b_uni = uni; params.b_gain = gain;
                params.b_position = pos;
            }
            _ => {
                osc_c = OscBase { on: enable, oct, semi, fine, bank: 0, pos, warp: warp.clamp(0.0, 1.0), unison: uni, gain, osc_type: 0, shape: 0 };
            }
        }
    }
    // Sub / noise oscillators (Serum Oscillator3 = noise, Oscillator4 = sub).
    // Noise -> osc D; sub -> osc C (overrides WT C when present, noted).
    if let Some(o3) = sp.modules.get("Oscillator3") {
        let enable = o3.f32("kParamEnable", 0.0) > 0.5;
        if enable || !o3.plain.is_empty() {
            let color = match o3.text("kParamNoiseType").unwrap_or("White") { "Pink" => 1, "Brown" => 2, _ => 0 };
            let gain = 10.0f32.powf(o3.f32("kParamVolume", 0.0) / 20.0).clamp(0.0, 2.0);
            osc_d = OscBase { on: enable, oct: o3.f32("kParamOctave", 0.0), semi: 0.0, fine: 0.0, bank: 0, pos: 0.5, warp: 0.0, unison: 1, gain, osc_type: 2, shape: color };
            cov.push("noise oscillator mapped (one-shot/pitch-track P10b)".into());
        }
    }
    if let Some(o4) = sp.modules.get("Oscillator4") {
        let enable = o4.f32("kParamEnable", 0.0) > 0.5;
        if enable || !o4.plain.is_empty() {
            let shape = match o4.text("kParamShape").unwrap_or("kSine") { "kRoundRect" => 1, "kTriangle" => 2, "kSquare" => 3, "kSaw" => 4, _ => 0 };
            let gain = 10.0f32.powf(o4.f32("kParamVolume", 0.0) / 20.0).clamp(0.0, 2.0);
            if osc_c.on { cov.push("sub overrides WT C (P10b 5th osc)".into()); }
            osc_c = OscBase { on: enable, oct: o4.f32("kParamOctave", -1.0), semi: 0.0, fine: 0.0, bank: 0, pos: 0.5, warp: 0.0, unison: 1, gain, osc_type: 1, shape };
        }
    }

    // Filter 1 (VoiceFilter0). Filter 2 → coverage.
    if let Some(vf) = sp.modules.get("VoiceFilter0") {
        let freq = vf.f32("kParamFreq", 0.5);
        let cutoff = (8.18 * 2697.0f32.powf(freq)).clamp(80.0, 18000.0);
        params.tone = cutoff;
        params.filter_resonance = (vf.f32("kParamReso", 0.0) / 100.0).clamp(0.0, 1.0);
        let ftype = vf.text("kParamType").unwrap_or("MgL12");
        params.filter_mode = filter_mode(ftype);
        // kParamDrive stored 0..100 (percent); Tide drive domain 0..24 dB.
        params.filter_drive = (vf.f32("kParamDrive", 0.0) / 100.0).clamp(0.0, 1.0) * 24.0;
        params.filter_mix = 1.0;
        // Note any type not exactly representable by the ladder/SVF/Multi
        // families (exotic Diffuser/RM/Wsp/Reverb/Comb/Phaser/Exp, plus
        // BandReject/ExpBPF/LNH/BPN/H6 etc.) so nothing converts silently.
        if !matches!(ftype,
            "MgL6" | "MgL12" | "MgL18" | "MgL24" | "LadderMg" | "LadderAcid" | "LadderEMS" | "DirtyMg"
            | "L12" | "L18" | "L24" | "H12" | "H18" | "H24" | "B12" | "B24"
            | "HP12" | "LH12" | "LP12" | "LP24" | "BP12")
        {
            cov.push(format!("filter type {ftype} approximated (P6)"));
        }
        if matches!(ftype, "HP12" | "LH12") {
            cov.push(format!("filter Multi {ftype} dual-SVF semantics (P-3 probe)"));
        }
        if vf.f32("kParamFat", 0.0) > 0.0 { cov.push("filter fat (P6b)".into()); }
        if vf.plain.contains_key("kParamLevel") { cov.push("filter level (P6b)".into()); }
        if vf.f32("kParamPan", 0.0).abs() > 0.01 { cov.push("filter pan (P6b)".into()); }
    }
    if let Some(vf1) = sp.modules.get("VoiceFilter1") {
        if !vf1.plain.is_empty() { cov.push("filter 2 + routing (P6b)".into()); }
    }

    // Amp envelope (Env0). Envs 1-3 → coverage.
    if let Some(e0) = sp.modules.get("Env0") {
        let atk = e0.f32("kParamAttack", 0.001) * 1000.0;
        let rel = e0.f32("kParamRelease", 0.18) * 1000.0;
        if atk > 500.0 { cov.push(format!("amp attack {atk:.0}ms clamped to 500ms (P5)")); }
        if rel > 1500.0 { cov.push(format!("amp release {rel:.0}ms clamped to 1500ms (P5)")); }
        params.attack = atk.clamp(1.0, 500.0);
        params.env_decay = (e0.f32("kParamDecay", 0.0) * 1000.0).clamp(0.0, 2000.0);
        params.env_sustain = e0.f32("kParamSustain", 1.0).clamp(0.0, 1.0);
        params.release = rel.clamp(5.0, 1500.0);
    }
    for i in 1..4 {
        if let Some(e) = sp.modules.get(&format!("Env{i}")) {
            if !e.plain.is_empty() { cov.push(format!("env {} (P5)", i + 1)); }
        }
    }

    // LFO 1 (LFO0). LFOs 1-9 → coverage.
    if let Some(l0) = sp.modules.get("LFO0") {
        let rate = l0.f32("kParamRate", 1.0);
        if rate > 20.0 { cov.push(format!("LFO1 rate {rate:.1}Hz clamped to 20Hz (P5)")); }
        params.lfo_hz = rate.clamp(0.01, 20.0);
        params.lfo_sync = l0.f32("kParamBeatSync", 0.0) > 0.5;
        params.lfo_on = true;
    }
    // LFOs 2-10 (LFO1-9 modules) -> module tree (verified id LFO n = 5+n).
    for i in 1..10 {
        if let Some(l) = sp.modules.get(&format!("LFO{i}")) {
            let rate = l.f32("kParamRate", 1.0);
            let sync = l.f32("kParamBeatSync", 0.0) > 0.5;
            p.modules.lfos[i] = crate::patch::LfoParams {
                rate: rate.clamp(0.01, 20.0),
                sync,
                ..Default::default()
            };
            if sync { cov.push(format!("LFO{} synced rate law (P5 probe)", i + 1)); }
            if rate > 20.0 { cov.push(format!("LFO{} rate {rate:.1}Hz clamped to 20Hz (P5)", i + 1)); }
            cov.push(format!("LFO{} shape/tension/mode approximated (P5b)", i + 1));
        }
    }

    // Macros 0-3 → Tide's 4 fixed macros (best-effort). 4-7 → coverage.
    let macro_fields = ["macro_motion", "macro_tone", "macro_space", "macro_texture"];
    let mut macro_used = false;
    for i in 0..8 {
        if let Some(m) = sp.modules.get(&format!("Macro{i}")) {
            let raw = m.f32("kParamValue", 0.0);
            if raw == 0.0 && m.plain.is_empty() { continue; }
            macro_used = true;
            let v = (raw / 100.0).clamp(0.0, 1.0);
            if i < 4 {
                match macro_fields[i] {
                    "macro_motion" => params.macro_motion = v,
                    "macro_tone" => params.macro_tone = v,
                    "macro_space" => params.macro_space = v,
                    _ => params.macro_texture = v,
                }
            } else {
                match i {
                    4 => params.macro5 = v,
                    5 => params.macro6 = v,
                    6 => params.macro7 = v,
                    _ => params.macro8 = v,
                }
            }
        }
    }
    if macro_used { cov.push("macros are fixed-function approximations (P5 assignable)".into()); }

    // Modulation routes: up to 64 mappable slots (8 host-param rows + 56 in the
    // module tree). dest strings live in `extra` (not plainParams); destModuleID
    // selects the target osc (0=A, 1=B) so B/C routes don't silently modulate A.
    // Source ids verified by corpus co-occurrence (probe_source_ids): LFO n=5+n
    // (6..15), Macro n=24+n (25..32), ModWheel=1. Env/note/vel ids still probe.
    let mut routes = [Route::default(); 8];
    let mut extra: Vec<Route> = Vec::new();
    let mut ri = 0;
    let mut dropped_slots = 0;
    for i in 0..64 {
        let Some(ms) = sp.modules.get(&format!("ModSlot{i}")) else { continue };
        let src = match ms.extra.get("source") {
            Some(PVal::List(l)) if !l.is_empty() => match l[0] { PVal::Int(s) => s, PVal::Float(f) => f as i64, _ => 0 },
            _ => 0,
        };
        if src == 0 { continue; }
        let dest_mod = match ms.extra.get("destModuleTypeString") { Some(PVal::Text(s)) => s.as_str(), _ => "" };
        let dest_param = match ms.extra.get("destModuleParamName") { Some(PVal::Text(s)) => s.as_str(), _ => "" };
        let dest_id = match ms.extra.get("destModuleID") { Some(PVal::Int(v)) => *v, Some(PVal::Float(v)) => *v as i64, _ => 0 };
        let amount = (ms.f32("kParamAmount", 0.0) / 100.0).clamp(-1.0, 1.0);
        let tsrc: Option<u8> = match src {
            6 => Some(0),                  // LFO1
            7 => Some(10), 8 => Some(11), 9 => Some(12), 10 => Some(13), 11 => Some(14),
            12 => Some(15), 13 => Some(16), 14 => Some(17), 15 => Some(18), // LFO2-10
            1 => Some(5),                  // ModWheel
            25 => Some(1), 26 => Some(2), 27 => Some(3), 28 => Some(4), // macros 1-4
            29 => Some(19), 30 => Some(20), 31 => Some(21), 32 => Some(22), // macros 5-8
            _ => None,
        };
        let tdst: Option<u8> = match (dest_mod, dest_param, dest_id) {
            ("VoiceFilter", "kParamFreq", 0) => Some(6),   // Cutoff (filter 1)
            ("VoiceFilter", "kParamReso", 0) => Some(7),   // Res
            ("Oscillator", "kParamVolume", 0) => Some(4),  // AGain
            ("Oscillator", "kParamVolume", 1) => Some(5),  // BGain
            ("WTOsc", "kParamTablePos", 0) => Some(0),     // APos
            ("WTOsc", "kParamTablePos", 1) => Some(1),     // BPos
            ("WTOsc", "kParamWarp", 0) => Some(2),         // AWarp
            ("WTOsc", "kParamWarp", 1) => Some(3),         // BWarp
            _ => None,
        };
        if let (Some(s), Some(d)) = (tsrc, tdst) {
            let r = Route { enabled: true, source: s, dest: d, depth: amount };
            if ri < 8 { routes[ri] = r; } else { extra.push(r); }
            ri += 1;
        } else {
            dropped_slots += 1;
        }
    }
    if dropped_slots > 0 { cov.push(format!("{dropped_slots} mod routes unmapped (P5 source-id decode)")); }

    // FX: map the five P7 effects into rack configs; chorus/delay/reverb stay
    // legacy until P8/P9; other FX units → coverage.
    let mut fx_other = 0;
    let mut rack_cfg: Vec<crate::fx::FxUnitConfig> = Vec::new();
    for r in 0..3 {
        if let Some(rack) = sp.modules.get(&format!("FXRack{r}")) {
            if let Some(PVal::List(fxs)) = rack.extra.get("FX") {
                for fx in fxs {
                    if let PVal::Map(fm) = fx {
                        for key in fm.keys() {
                            let inner = match fm.get(key) { Some(PVal::Map(m)) => Some(m), _ => None };
                            let kf = |name: &str, d: f32| -> f32 {
                                // Serum FX params live under plainParams (may be
                                // the "default" sentinel); fall back to inner.
                                let m = match inner.and_then(|m| m.get("plainParams")) {
                                    Some(PVal::Map(pm)) => Some(pm),
                                    _ => inner,
                                };
                                m.and_then(|m| m.get(name)).map(|v| match v { PVal::Float(f) => *f as f32, PVal::Int(i) => *i as f32, _ => d }).unwrap_or(d)
                            };
                            match key.as_str() {
                                "FXEQ" => { rack_cfg.push(crate::fx::FxUnitConfig { kind: 0, ..Default::default() }); cov.push("FXEQ bands approximated (P7b)".into()); }
                                "FXComp" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 1, ..Default::default() };
                                    c.p = [kf("kParamThreshold", -20.0), kf("kParamRatio", 4.0).max(1.0), kf("kParamAttack", 1.0), kf("kParamRelease", 50.0), kf("kParamGain", 0.0), 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXComp model approximated (P7b)".into());
                                }
                                "FXDistortion" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 2, ..Default::default() };
                                    c.p = [(kf("kParamDrive", 0.0) / 100.0).clamp(0.0, 1.0), kf("kParamType", 0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXDistortion type law (P7b)".into());
                                }
                                "FXUtils" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 3, ..Default::default() };
                                    c.p = [kf("kParamGain", 1.0), kf("kParamPan", 0.0), kf("kParamWidth", 1.0), 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c);
                                }
                                "FXFilter" => { cov.push("FXFilter (P7b params + stereo)".into()); }
                                "FXFlanger" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 5, ..Default::default() };
                                    c.mix = kf("kParamMix", 0.5).clamp(0.0, 1.0);
                                    c.p = [kf("kParamRate", 0.5), kf("kParamDepth", 0.5), kf("kParamFeedback", 0.3), 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXFlanger params approximated (P8b)".into());
                                }
                                "FXPhaser" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 6, ..Default::default() };
                                    c.mix = kf("kParamMix", 0.5).clamp(0.0, 1.0);
                                    c.p = [kf("kParamRate", 0.5), kf("kParamDepth", 0.5), kf("kParamStages", 4.0), 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXPhaser params approximated (P8b)".into());
                                }
                                "FXHyperD" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 7, ..Default::default() };
                                    c.mix = kf("kParamMix", 0.5).clamp(0.0, 1.0);
                                    c.p = [kf("kParamRate", 0.3), kf("kParamDepth", 0.5), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXHyperD params approximated (P8b)".into());
                                }
                                "FXBode" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 8, ..Default::default() };
                                    c.mix = kf("kParamMix", 0.5).clamp(0.0, 1.0);
                                    c.p = [kf("kParamShift", 0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXBode ring-mod approx, image suppression (P8b)".into());
                                }
                                "FXChorus" => { params.chorus_on = true; }
                                "FXDelay" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 9, ..Default::default() };
                                    c.mix = kf("kParamMix", 0.4).clamp(0.0, 1.0);
                                    c.p = [kf("kParamTime", 375.0), kf("kParamFeedback", 0.4), kf("kParamSync", 0.0), kf("kParamDiv", 4.0), kf("kParamPingPong", 0.0), 0.0, 0.0, 0.0];
                                    rack_cfg.push(c); cov.push("FXDelay sync bounds (P8b probe)".into());
                                }
                                "FXReverb" => { params.reverb_on = true; cov.push("FXReverb type RT60 law (P9b probe)".into()); }
                                "FXConv" => { cov.push("FXConv IR loading + latency compensation (P9b)".into()); }
                                "FXSplitMS" => {
                                    let mut c = crate::fx::FxUnitConfig { kind: 11, ..Default::default() };
                                    c.p = [kf("kParamMidGain", 1.0), kf("kParamSideGain", 1.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                                    rack_cfg.push(c);
                                }
                                "FXSplit" | "FXSplit3" => { cov.push(format!("{key} parallel band routing (P9b)")); }
                                k if k.starts_with("FX") => { fx_other += 1; }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
    if fx_other > 0 { cov.push(format!("{fx_other} FX units (P8-P9 racks)")); }
    p.modules.fx_rack = rack_cfg;

    // Arp (P14: swing/latch/divisions; direction/gate best-effort).
    if let Some(arp) = sp.modules.get("Arp0") {
        if arp.f32("kParamEnabled", 0.0) > 0.5 {
            p.arp = ArpState {
                on: true,
                swing: (arp.f32("kParamSwing", 0.0) / 100.0).clamp(0.0, 0.5),
                latch: arp.f32("kParamLatch", 0.0) > 0.5,
                gate: arp.f32("kParamGate", 0.5).clamp(0.05, 0.95),
                ..Default::default()
            };
            cov.push("arp direction/division law (P14b probe)".into());
        }
    }

    // Global master volume + voicing coverage.
    if let Some(g) = sp.modules.get("Global0") {
        params.level = g.f32("kParamMasterVolume", 0.6).clamp(0.0, 1.0);
        if g.f32("kParamMonoToggle", 0.0) > 0.5 { cov.push("mono/legato voicing (P10b)".into()); }
        if g.f32("kParamPolyCount", 8.0) != 8.0 { cov.push("polyphony count (P10b)".into()); }
    }

    params.sanitize();
    p.params = params;
    p.oscx = oscx;
    p.osc_c = osc_c;
    p.osc_d = osc_d;
    p.routes = routes;
    p.modules.routes_extra = extra;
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
            vec![("WTOsc0", wt_mod("S2 Tables/Digital/Basic OPL.wav", 77.5))],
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
        assert_eq!(p.params.filter_mode, crate::filter::FilterMode::MgL24 as u8); // MgL24 ladder
        assert!((p.params.attack - 2.0).abs() < 0.1);
        assert!((p.params.release - 1500.0).abs() < 1.0);
        assert!((p.params.macro_motion - 0.5).abs() < 1e-6);
    }

    #[test]
    fn convert_maps_filter_type_families() {
        use crate::filter::FilterMode as F;
        for (ty, want) in [
            ("MgL6", F::MgL6), ("MgL18", F::MgL18), ("LadderAcid", F::LadderAcid),
            ("LadderEMS", F::LadderEMS), ("L18", F::L18), ("H24", F::H24),
            ("B24", F::B24), ("LH12", F::MultiLH12), ("HP12", F::MultiHP12), ("DirtyMg", F::DirtyMg),
        ] {
            let vf = module(vec![("kParamType", PVal::Text(ty.into()))], vec![]);
            let sp = preset_with(vec![("VoiceFilter0", vf)]);
            let p = serum_to_patchv2(&sp, "X");
            assert_eq!(p.params.filter_mode, want as u8, "type {ty}");
        }
    }

    #[test]
    fn convert_notes_unrepresentable_filter_types() {
        // I1: no non-exact type may convert silently.
        for ty in ["BandReject", "ExpBPF", "LNH24", "BPN12", "H6", "Diffuser", "RM", "Wsp"] {
            let vf = module(vec![("kParamType", PVal::Text(ty.into()))], vec![]);
            let sp = preset_with(vec![("VoiceFilter0", vf)]);
            let p = serum_to_patchv2(&sp, "X");
            assert!(p.coverage.iter().any(|c| c.contains("approximated")), "type {ty} must be noted");
        }
    }

    #[test]
    fn convert_maps_fx_rack_units() {
        let dist = PVal::Map([("kParamDrive".to_string(), PVal::Float(50.0))].into_iter().collect());
        let utils = PVal::Map([("kParamGain".to_string(), PVal::Float(2.0))].into_iter().collect());
        let fx = PVal::List(vec![
            PVal::Map([("FXDistortion".to_string(), dist)].into_iter().collect()),
            PVal::Map([("FXUtils".to_string(), utils)].into_iter().collect()),
        ]);
        let rack = module(vec![], vec![("FX", fx)]);
        let sp = preset_with(vec![("FXRack0", rack)]);
        let p = serum_to_patchv2(&sp, "X");
        assert_eq!(p.modules.fx_rack.len(), 2);
        assert_eq!(p.modules.fx_rack[0].kind, 2); // distortion
        assert!((p.modules.fx_rack[0].p[0] - 0.5).abs() < 1e-6); // drive 50/100
        assert_eq!(p.modules.fx_rack[1].kind, 3); // utils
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
        assert_eq!(p.osc_d.osc_type, 2, "noise mapped to osc D");
        assert_eq!(p.osc_c.osc_type, 1, "sub mapped to osc C");
        assert!(joined.contains("env 2"));
        assert!(joined.contains("mono/legato"));
    }

    #[test]
    fn convert_noise_sub_keys_and_gain() {
        // I1/I2/I3: correct corpus keys + dB gain law + honor enable.
        let o3 = module(vec![("kParamEnable", PVal::Float(1.0)), ("kParamNoiseType", PVal::Text("Pink".into())), ("kParamVolume", PVal::Float(0.0))], vec![]);
        let o4 = module(vec![("kParamEnable", PVal::Float(1.0)), ("kParamShape", PVal::Text("kTriangle".into())), ("kParamVolume", PVal::Float(0.0))], vec![]);
        let sp = preset_with(vec![("Oscillator3", o3), ("Oscillator4", o4)]);
        let p = serum_to_patchv2(&sp, "X");
        assert_eq!(p.osc_d.osc_type, 2);
        assert_eq!(p.osc_d.shape, 1, "Pink via kParamNoiseType");
        assert!((p.osc_d.gain - 1.0).abs() < 1e-5, "vol 0 = unity gain");
        assert_eq!(p.osc_c.osc_type, 1);
        assert_eq!(p.osc_c.shape, 2, "kTriangle");
        assert!((p.osc_c.gain - 1.0).abs() < 1e-5);
        // disabled noise stays off even with stored params.
        let o3off = module(vec![("kParamEnable", PVal::Float(0.0)), ("kParamNoiseType", PVal::Text("Brown".into()))], vec![]);
        let sp2 = preset_with(vec![("Oscillator3", o3off)]);
        let p2 = serum_to_patchv2(&sp2, "X");
        assert!(!p2.osc_d.on, "disabled noise must stay off");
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
    fn convert_wt_pos_uses_1_to_256_scale() {
        let om = module(vec![], vec![("WTOsc0", PVal::Map(BTreeMap::from([
            ("relativePathToWT".to_string(), PVal::Text("X.wav".into())),
            ("plainParams".to_string(), PVal::Map(BTreeMap::from([
                ("kParamTablePos".to_string(), PVal::Float(129.0)),
            ]))),
        ])))]);
        let sp = preset_with(vec![("Oscillator0", om)]);
        let p = serum_to_patchv2(&sp, "Bass");
        assert!((p.params.shape - (129.0 - 1.0) / 255.0).abs() < 1e-5, "pos {}", p.params.shape);
        // absent kParamTablePos → stored default 1 → first frame (pos 0)
        let om2 = module(vec![], vec![("WTOsc0", PVal::Map(BTreeMap::from([
            ("relativePathToWT".to_string(), PVal::Text("X.wav".into())),
        ])))]);
        let p2 = serum_to_patchv2(&preset_with(vec![("Oscillator0", om2)]), "Bass");
        assert!(p2.params.shape.abs() < 1e-6);
    }

    #[test]
    fn convert_maps_mod_routes_from_extra() {
        let ms = Module {
            name: String::new(),
            plain: BTreeMap::from([("kParamAmount".to_string(), PVal::Float(50.0))]),
            extra: BTreeMap::from([
                ("source".to_string(), PVal::List(vec![PVal::Int(6), PVal::Int(0)])),
                ("destModuleTypeString".to_string(), PVal::Text("VoiceFilter".into())),
                ("destModuleParamName".to_string(), PVal::Text("kParamFreq".into())),
                ("destModuleID".to_string(), PVal::Int(0)),
            ]),
        };
        let p = serum_to_patchv2(&preset_with(vec![("ModSlot0", ms)]), "Bass");
        assert!(p.routes[0].enabled);
        assert_eq!(p.routes[0].source, 0); // LFO1
        assert_eq!(p.routes[0].dest, 6); // Cutoff
        assert!((p.routes[0].depth - 0.5).abs() < 1e-6);
    }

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

    /// Corpus-wide conversion invariants (env-gated): guard against the unit
    /// errors that shipped green before (WT-pos pinned, 0 routes, vol scale).
    #[test]
    #[ignore]
    fn corpus_conversion_invariants() {
        let root = std::env::var("TIDE_SERUM_ROOT").expect("TIDE_SERUM_ROOT");
        let factory = std::path::Path::new(&root).join("Presets").join("Factory");
        let mut mid_pos = 0;
        let mut total_routes = 0;
        let mut vol0_unity = 0;
        let mut stack = vec![factory];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() { stack.push(path); }
                else if path.extension().map(|x| x == "SerumPreset").unwrap_or(false) {
                    if let Ok(sp) = crate::serum::parse(&std::fs::read(&path).unwrap()) {
                        let p = serum_to_patchv2(&sp, "X");
                        if p.params.shape > 0.01 && p.params.shape < 0.99 { mid_pos += 1; }
                        total_routes += p.routes.iter().filter(|r| r.enabled).count();
                        // an enabled osc at stored vol 0 maps to unity gain (~1)
                        if p.params.a_on && (p.params.a_gain - 1.0).abs() < 0.02 { vol0_unity += 1; }
                    }
                }
            }
        }
        assert!(mid_pos > 50, "WT positions must spread across the scale (mid_pos {mid_pos})");
        assert!(total_routes > 100, "mod routes must map corpus-wide (total {total_routes})");
        assert!(vol0_unity > 50, "vol 0 = unity gain (vol0_unity {vol0_unity})");
    }

    /// Probe (P-4): verify Serum mod-source id hypotheses by co-occurrence with
    /// edited modules. LFO n = 5+n (LFO1=6 .. LFO10=15); Macro n = 24+n
    /// (Macro1=25 .. Macro8=32). Prints counts; not a hard assertion.
    #[test]
    #[ignore]
    fn probe_source_ids() {
        let root = std::env::var("TIDE_SERUM_ROOT").expect("TIDE_SERUM_ROOT");
        let factory = std::path::Path::new(&root).join("Presets").join("Factory");
        // src_id -> (presets using it, of those how many have the hypoth module)
        let mut lfo = [(0u32, 0u32); 16];
        let mut mac = [(0u32, 0u32); 33];
        let mut stack = vec![factory];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() { stack.push(path); }
                else if path.extension().map(|x| x == "SerumPreset").unwrap_or(false) {
                    if let Ok(sp) = crate::serum::parse(&std::fs::read(&path).unwrap()) {
                        let mut ids = std::collections::BTreeSet::new();
                        for i in 0..64 {
                            if let Some(ms) = sp.modules.get(&format!("ModSlot{i}")) {
                                if let Some(PVal::List(l)) = ms.extra.get("source") {
                                    if let Some(PVal::Int(s)) = l.first() { ids.insert(*s); }
                                    else if let Some(PVal::Float(f)) = l.first() { ids.insert(*f as i64); }
                                }
                            }
                        }
                        for s in ids {
                            if (6..=15).contains(&s) {
                                let idx = (s - 6) as usize; // LFO module index
                                lfo[s as usize].0 += 1;
                                if sp.modules.contains_key(&format!("LFO{idx}")) { lfo[s as usize].1 += 1; }
                            }
                            if (25..=32).contains(&s) {
                                let idx = (s - 25) as usize;
                                mac[s as usize].0 += 1;
                                if sp.modules.contains_key(&format!("Macro{idx}")) { mac[s as usize].1 += 1; }
                            }
                        }
                    }
                }
            }
        }
        for s in 6..=15 { println!("LFO id {s} (LFO{}): used {} co-occurs-module {}", s - 5, lfo[s].0, lfo[s].1); }
        for s in 25..=32 { println!("Macro id {s} (Macro{}): used {} co-occurs-module {}", s - 24, mac[s].0, mac[s].1); }
    }
}
