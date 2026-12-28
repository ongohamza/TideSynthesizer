//! Versioned coherent patch model + factory/user presets + browser (Prompt 16).
//!
//! Patch = persistent sound base values (typed physical units), bank id/version,
//! LFO custom curve, eight modulation routes, ARP, pitch range, internal tempo.
//! Appearance/device preferences, favorites metadata and transient wheels/notes
//! are SEPARATE and never serialized into a patch. Legacy five-value arrays and
//! older 30-parameter host state migrate with neutral defaults; an old enabled
//! LFO migrates once into explicit route 0 (+/-0.5 octave). All file IO and
//! validation happen off the audio thread with a bounded file size.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod convert;

pub const PATCH_SCHEMA: u32 = 1;
pub const MAX_PATCH_BYTES: usize = 256 * 1024;
pub const SEED_BANK: &str = "tide-original";
pub const TUNED_BANK: &str = "tide-tuned-20261129";

/// Typed physical sound parameters (base values, no modulation/transients).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundParams {
    pub shape: f32,
    pub attack: f32,
    pub release: f32,
    pub tone: f32,
    pub level: f32,
    pub env_decay: f32,
    pub env_sustain: f32,
    pub filter_mode: u8,
    pub filter_resonance: f32,
    pub filter_drive: f32,
    pub filter_mix: f32,
    pub lfo_on: bool,
    pub lfo_shape: u8,
    pub lfo_hz: f32,
    pub lfo_phase: f32,
    pub lfo_smooth: f32,
    pub lfo_sync: bool,
    pub lfo_div: u8,
    pub a_on: bool,
    pub a_oct: f32,
    pub a_semi: f32,
    pub a_fine: f32,
    pub a_warp: f32,
    pub a_uni: u8,
    pub a_gain: f32,
    pub b_on: bool,
    pub b_position: f32,
    pub b_oct: f32,
    pub b_semi: f32,
    pub b_fine: f32,
    pub b_warp: f32,
    pub b_uni: u8,
    pub b_gain: f32,
    pub chorus_on: bool,
    pub chorus_rate: f32,
    pub chorus_depth: f32,
    pub chorus_mix: f32,
    pub delay_on: bool,
    pub delay_time: f32,
    pub delay_feedback: f32,
    pub delay_mix: f32,
    /// Tempo-synced delay time + note-division index (0..13).
    pub delay_sync: bool,
    pub delay_div: u8,
    pub reverb_on: bool,
    pub reverb_size: f32,
    pub reverb_damp: f32,
    pub reverb_mix: f32,
    /// Tempo-synced reverb decay RT60 + note-division index (0..15).
    pub reverb_sync: bool,
    pub reverb_div: u8,
    pub macro_motion: f32,
    pub macro_tone: f32,
    pub macro_space: f32,
    pub macro_texture: f32,
    #[serde(default)]
    pub macro5: f32,
    #[serde(default)]
    pub macro6: f32,
    #[serde(default)]
    pub macro7: f32,
    #[serde(default)]
    pub macro8: f32,
    pub pitch_range: u8,
    pub tempo_fallback: f32,
}

impl Default for SoundParams {
    fn default() -> Self {
        Self {
            shape: 0.5, attack: 12., release: 180., tone: 6000., level: 0.6,
            env_decay: 0., env_sustain: 1., filter_mode: 0, filter_resonance: 0.,
            filter_drive: 0., filter_mix: 1., lfo_on: false, lfo_shape: 0, lfo_hz: 1.,
            lfo_phase: 0., lfo_smooth: 0., lfo_sync: false, lfo_div: 3,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_warp: 0., a_uni: 1, a_gain: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_warp: 0., b_uni: 1, b_gain: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0.,
            macro5: 0., macro6: 0., macro7: 0., macro8: 0.,
            pitch_range: 2, tempo_fallback: 120.,
        }
    }
}

impl SoundParams {
    /// Clamp every field to its physical domain; reject non-finite by resetting
    /// that field to its default. Returns true if any field was corrected.
    pub fn sanitize(&mut self) -> bool {
        let d = SoundParams::default();
        let mut fixed = false;
        macro_rules! clamp {
            ($f:ident, $min:expr, $max:expr, $def:expr) => {
                if !self.$f.is_finite() { self.$f = $def; fixed = true; }
                let c = self.$f.clamp($min, $max);
                if c != self.$f { self.$f = c; fixed = true; }
            };
        }
        clamp!(shape, 0., 1., d.shape);
        clamp!(attack, 1., 5000., d.attack);
        clamp!(release, 5., 10000., d.release);
        clamp!(tone, 80., 18000., d.tone);
        clamp!(level, 0., 1., d.level);
        clamp!(env_decay, 0., 10000., d.env_decay);
        clamp!(env_sustain, 0., 1., d.env_sustain);
        clamp!(filter_resonance, 0., 1., d.filter_resonance);
        clamp!(filter_drive, 0., 24., d.filter_drive);
        clamp!(filter_mix, 0., 1., d.filter_mix);
        clamp!(lfo_hz, 0.01, 20., d.lfo_hz);
        clamp!(lfo_phase, 0., 360., d.lfo_phase);
        clamp!(lfo_smooth, 0., 1., d.lfo_smooth);
        clamp!(a_oct, -2., 2., d.a_oct);
        clamp!(a_semi, -12., 12., d.a_semi);
        clamp!(a_fine, -100., 100., d.a_fine);
        clamp!(a_warp, 0., 1., d.a_warp);
        clamp!(a_gain, 0., 1., d.a_gain);
        clamp!(b_position, 0., 1., d.b_position);
        clamp!(b_oct, -2., 2., d.b_oct);
        clamp!(b_semi, -12., 12., d.b_semi);
        clamp!(b_fine, -100., 100., d.b_fine);
        clamp!(b_warp, 0., 1., d.b_warp);
        clamp!(b_gain, 0., 1., d.b_gain);
        clamp!(chorus_rate, 0.05, 5., d.chorus_rate);
        clamp!(chorus_depth, 0., 1., d.chorus_depth);
        clamp!(chorus_mix, 0., 1., d.chorus_mix);
        clamp!(delay_time, 1., 4000., d.delay_time);
        clamp!(delay_feedback, 0., 0.95, d.delay_feedback);
        clamp!(delay_mix, 0., 1., d.delay_mix);
        clamp!(reverb_size, 0., 1., d.reverb_size);
        clamp!(reverb_damp, 0., 1., d.reverb_damp);
        clamp!(reverb_mix, 0., 1., d.reverb_mix);
        clamp!(macro_motion, 0., 1., d.macro_motion);
        clamp!(macro_tone, 0., 1., d.macro_tone);
        clamp!(macro_space, 0., 1., d.macro_space);
        clamp!(macro_texture, 0., 1., d.macro_texture);
        clamp!(macro5, 0., 1., d.macro5);
        clamp!(macro6, 0., 1., d.macro6);
        clamp!(macro7, 0., 1., d.macro7);
        clamp!(macro8, 0., 1., d.macro8);
        clamp!(tempo_fallback, 30., 300., d.tempo_fallback);
        if self.filter_mode > crate::filter::FilterMode::MultiLH12 as u8 { self.filter_mode = 0; fixed = true; }
        if self.lfo_shape > 5 { self.lfo_shape = 0; fixed = true; }
        if self.lfo_div > 6 { self.lfo_div = 3; fixed = true; }
        if self.delay_div >= crate::modulation::DELAY_DIV_COUNT as u8 { self.delay_div = 4; fixed = true; }
        if self.reverb_div >= crate::modulation::REVERB_DIV_COUNT as u8 { self.reverb_div = 10; fixed = true; }
        if self.a_uni < 1 || self.a_uni > 16 { self.a_uni = 1; fixed = true; }
        if self.b_uni < 1 || self.b_uni > 16 { self.b_uni = 1; fixed = true; }
        if self.pitch_range < 1 || self.pitch_range > 24 { self.pitch_range = 2; fixed = true; }
        fixed
    }
}

/// One modulation route (structural, typed indices validated against enums).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Route {
    pub enabled: bool,
    pub source: u8, // ModSource index 0..26 (MOD_SOURCE_COUNT)
    pub dest: u8,   // ModDest index 0..19
    pub depth: f32, // -1..1
}
impl Default for Route {
    fn default() -> Self { Self { enabled: false, source: 0, dest: 6, depth: 0. } }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArpState {
    pub on: bool,
    pub dir: u8,
    pub div: u8,
    pub oct: u8,
    pub gate: f32,
    pub mode: u8,
    pub route: u8,
    pub pattern: [u32; 16],
    #[serde(default)]
    pub swing: f32,
    #[serde(default)]
    pub latch: bool,
}
impl Default for ArpState {
    fn default() -> Self { Self { on: false, dir: 0, div: 1, oct: 1, gate: 0.5, mode: 0, route: 0, pattern: [0; 16], swing: 0.0, latch: false } }
}

/// A complete coherent sound patch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub bank_id: String,
    pub bank_version: u32,
    pub params: SoundParams,
    pub lfo_curve: Vec<(f32, f32)>,
    pub routes: [Route; 8],
    pub arp: ArpState,
    #[serde(default)]
    pub osc_c: crate::engine::osc::OscBase,
    #[serde(default)]
    pub osc_d: crate::engine::osc::OscBase,
    #[serde(default)]
    pub oscx: [crate::engine::osc::OscExtra; 4],
    #[serde(default = "half")]
    pub joy_x: f32,
    #[serde(default = "half")]
    pub joy_y: f32,
    #[serde(default)]
    pub joy_xsrc: u8,
    #[serde(default)]
    pub joy_ysrc: u8,
}
fn half() -> f32 { 0.5 }
impl Default for Patch {
    fn default() -> Self {
        Self {
            schema: PATCH_SCHEMA,
            id: "init".into(),
            name: "Init".into(),
            tags: vec!["Init".into()],
            bank_id: SEED_BANK.into(),
            bank_version: 1,
            params: SoundParams::default(),
            lfo_curve: Vec::new(),
            routes: [Route::default(); 8],
            arp: ArpState::default(),
            osc_c: crate::engine::osc::OscBase::default(),
            osc_d: crate::engine::osc::OscBase::default(),
            oscx: [crate::engine::osc::OscExtra::default(); 4],
            joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
        }
    }
}

impl Patch {
    /// Validate + clamp a whole patch atomically. Returns Err on unknown schema
    /// or invalid structural fields (routes/curve/bank); caller rolls back.
    pub fn validated(mut self) -> Result<Self, String> {
        if self.schema != PATCH_SCHEMA {
            return Err(format!("unsupported patch schema {}", self.schema));
        }
        if self.id.is_empty() || self.name.is_empty() {
            return Err("patch id/name required".into());
        }
        if self.bank_id != SEED_BANK && self.bank_id != TUNED_BANK {
            return Err(format!("unknown bank {}", self.bank_id));
        }
        self.params.sanitize();
        for r in self.routes.iter_mut() {
            if r.source >= crate::engine::modmatrix::MOD_SOURCE_COUNT || r.dest > 19 {
                return Err("invalid route source/dest".into());
            }
            if !r.depth.is_finite() || r.depth < -1. || r.depth > 1. {
                return Err("invalid route depth".into());
            }
        }
        if self.arp.dir > 3 || self.arp.div > 3 || self.arp.oct < 1 || self.arp.oct > 3 {
            return Err("invalid arp state".into());
        }
        if !self.arp.gate.is_finite() { return Err("invalid arp gate".into()); }
        self.arp.gate = self.arp.gate.clamp(0.05, 0.95);
        // custom curve: 2..32 points, x increasing, endpoints equal, y in [-1,1]
        if !self.lfo_curve.is_empty() {
            let c = &self.lfo_curve;
            if c.len() < 2 || c.len() > 32 { return Err("invalid curve point count".into()); }
            if (c[0].1 - c[c.len() - 1].1).abs() > 1e-4 { return Err("curve endpoints differ".into()); }
            for w in c.windows(2) {
                if w[1].0 <= w[0].0 || w[0].1.abs() > 1. || w[1].1.abs() > 1.
                    || !w[0].0.is_finite() || !w[1].0.is_finite() {
                    return Err("invalid curve points".into());
                }
            }
        }
        Ok(self)
    }

    /// Migrate a legacy five-value array [shape, attack, release, tone, level].
    pub fn from_legacy5(name: &str, v: &[f32; 5], bank: &str) -> Self {
        let mut p = Patch::default();
        p.id = name.to_lowercase().replace(' ', "-");
        p.name = name.into();
        p.bank_id = bank.into();
        p.params.shape = v[0];
        p.params.attack = v[1];
        p.params.release = v[2];
        p.params.tone = v[3];
        p.params.level = v[4];
        p.tags = vec![derive_tag(name)];
        p.params.sanitize();
        p
    }

    /// Migrate older 30-parameter host state (id -> physical value map). New
    /// fields stay neutral; an old enabled LFO migrates once into route 0.
    pub fn from_legacy_map(name: &str, map: &BTreeMap<String, f64>, bank: &str) -> Self {
        let mut p = Patch::default();
        p.id = name.to_lowercase().replace(' ', "-");
        p.name = name.into();
        p.bank_id = bank.into();
        apply_map(&mut p.params, map);
        p.params.sanitize();
        if p.params.lfo_on {
            // explicit visible route 0: LFO1 -> cutoff, depth 0.25 (= +/-0.5 oct)
            p.routes[0] = Route { enabled: true, source: 0, dest: 6, depth: 0.25 };
        }
        p
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Result<Self, String> {
        if s.len() > MAX_PATCH_BYTES { return Err("patch too large".into()); }
        let p: Patch = serde_json::from_str(s).map_err(|e| e.to_string())?;
        p.validated()
    }
}

fn derive_tag(name: &str) -> String {
    let n = name.to_lowercase();
    if n.starts_with("bass") { "Bass".into() }
    else if n.starts_with("keys") { "Keys".into() }
    else if n.starts_with("lead") { "Lead".into() }
    else if n.starts_with("pad") { "Pads".into() }
    else if n.starts_with("init") { "Init".into() }
    else { "Textures".into() }
}

/// Patch schema v2 (Serum-2 parity program). The legacy param-core maps 1:1 to
/// the host params (façade); `content` holds runtime-resolved asset path refs
/// (populated by the P4 converter, resolved by the P2b registry); `modules` is
/// an extensible tree that later phases populate as their engines land (empty
/// in P2a). Each state field has exactly one owner — core fields migrate into
/// modules incrementally, never duplicated.
pub const PATCH_SCHEMA_V2: u32 = 2;

/// Relative content path references (Serum `relativePathToWT` etc.), resolved
/// at runtime against the Serum content root. Empty until the P4 converter.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContentRefs {
    pub wavetables: Vec<String>,
    pub samples: Vec<String>,
    pub impulses: Vec<String>,
    pub sfz: Vec<String>,
}

/// P5: one curved envelope (ENV2-4; ENV1 is the amp envelope host params).
/// Times in seconds; curve is the stage tension (-1..1, 0 = linear).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnvParams {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub curve: f32,
}
impl Default for EnvParams {
    fn default() -> Self { Self { attack: 0.001, decay: 0.1, sustain: 1.0, release: 0.1, curve: 0.0 } }
}

/// P5: one LFO (LFO2-10; LFO1 is the host-param LFO). rate Hz when unsynced;
/// div indexes the sync ladder when synced; mode 0=Free 1=Trig 2=Env.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LfoParams {
    pub rate: f32,
    pub sync: bool,
    pub div: u8,
    pub shape: u8,
    pub tension: f32,
    pub mode: u8,
    pub phase: f32,
}
impl Default for LfoParams {
    fn default() -> Self { Self { rate: 1.0, sync: false, div: 0, shape: 0, tension: 0.5, mode: 0, phase: 0.0 } }
}

/// Extensible Serum-style module tree. P5 adds the deep modulation modules:
/// matrix rows 8-63 (rows 0-7 are host-param-backed), 4 curved envelopes and
/// 10 LFOs. serde-default keeps older v2 documents parseable.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModuleTree {
    /// Matrix rows 8..63 (up to 56 extra slots beyond the 8 host-param rows).
    /// Vec (not a fixed array) so serde/Default derive cleanly; patch-state only.
    pub routes_extra: Vec<Route>,
    pub envs: [EnvParams; 4],
    pub lfos: [LfoParams; 10],
    /// P7: ordered FX rack configuration (rebuilt off-RT into engine state).
    pub fx_rack: Vec<crate::fx::FxUnitConfig>,
}

impl ModuleTree {
    pub fn is_empty(&self) -> bool {
        !self.routes_extra.iter().any(|r| r.enabled)
            && self.envs == [EnvParams::default(); 4]
            && self.lfos == [LfoParams::default(); 10]
    }

    /// Clamp module params to finite physical domains so a hostile/corrupt doc
    /// cannot poison the audio path with NaN (mirrors SoundParams::sanitize).
    pub fn sanitize(&mut self) {
        self.routes_extra.truncate(56);
        self.fx_rack.truncate(8);
        for u in self.fx_rack.iter_mut() {
            u.kind = u.kind.min(11);
            if !u.mix.is_finite() { u.mix = 1.0; }
            u.mix = u.mix.clamp(0.0, 1.0);
            for v in u.p.iter_mut() {
                if !v.is_finite() { *v = 0.0; }
            }
            // Per-kind domain clamps so finite hostile values cannot overflow.
            let c = |v: &mut f32, lo: f32, hi: f32| { *v = v.clamp(lo, hi); };
            match u.kind {
                0 => { for i in [0, 2, 4] { c(&mut u.p[i], -24.0, 24.0); } for i in [1, 3, 5] { c(&mut u.p[i], 20.0, 20000.0); } }
                1 => { c(&mut u.p[0], -60.0, 0.0); c(&mut u.p[1], 1.0, 100.0); c(&mut u.p[2], 0.1, 1000.0); c(&mut u.p[3], 1.0, 5000.0); c(&mut u.p[4], -24.0, 24.0); }
                2 => { c(&mut u.p[0], 0.0, 1.0); c(&mut u.p[1], 0.0, 3.0); }
                3 => { c(&mut u.p[0], 0.0, 4.0); c(&mut u.p[1], -1.0, 1.0); c(&mut u.p[2], 0.0, 2.0); }
                4 => { c(&mut u.p[1], 0.0, 22.0); c(&mut u.p[2], 20.0, 20000.0); c(&mut u.p[3], 0.0, 1.0); }
                5 => { c(&mut u.p[0], 0.01, 20.0); c(&mut u.p[1], 0.0, 1.0); c(&mut u.p[2], 0.0, 0.9); }
                6 => { c(&mut u.p[0], 0.01, 20.0); c(&mut u.p[1], 0.0, 1.0); c(&mut u.p[2], 2.0, 8.0); }
                7 => { c(&mut u.p[0], 0.01, 20.0); c(&mut u.p[1], 0.0, 1.0); }
                8 => { c(&mut u.p[0], -2000.0, 2000.0); }
                9 => { c(&mut u.p[0], 1.0, 2000.0); c(&mut u.p[1], 0.0, 0.95); c(&mut u.p[3], 1.0, 64.0); }
                11 => { c(&mut u.p[0], 0.0, 4.0); c(&mut u.p[1], 0.0, 4.0); }
                _ => {}
            }
        }
        for r in self.routes_extra.iter_mut() {
            if r.source >= crate::engine::modmatrix::MOD_SOURCE_COUNT { r.source = 0; r.enabled = false; }
            if r.dest > 19 { r.dest = 0; r.enabled = false; }
            if !r.depth.is_finite() { r.depth = 0.0; r.enabled = false; }
            r.depth = r.depth.clamp(-1.0, 1.0);
        }
        for e in self.envs.iter_mut() {
            let d = EnvParams::default();
            if !e.attack.is_finite() { e.attack = d.attack; }
            if !e.decay.is_finite() { e.decay = d.decay; }
            if !e.sustain.is_finite() { e.sustain = d.sustain; }
            if !e.release.is_finite() { e.release = d.release; }
            if !e.curve.is_finite() { e.curve = d.curve; }
            e.attack = e.attack.clamp(0.0, 30.0);
            e.decay = e.decay.clamp(0.0, 30.0);
            e.sustain = e.sustain.clamp(0.0, 1.0);
            e.release = e.release.clamp(0.0, 30.0);
            e.curve = e.curve.clamp(-1.0, 1.0);
        }
        for l in self.lfos.iter_mut() {
            let d = LfoParams::default();
            if !l.rate.is_finite() { l.rate = d.rate; }
            if !l.tension.is_finite() { l.tension = d.tension; }
            if !l.phase.is_finite() { l.phase = d.phase; }
            l.rate = l.rate.clamp(0.01, 20.0);
            l.tension = l.tension.clamp(0.0, 1.0);
            l.phase = l.phase.clamp(0.0, 360.0);
            l.div = l.div.min(6);
            l.shape = l.shape.min(5);
            l.mode = l.mode.min(2);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PatchV2 {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub bank_id: String,
    pub bank_version: u32,
    pub params: SoundParams,
    pub lfo_curve: Vec<(f32, f32)>,
    pub routes: [Route; 8],
    pub arp: ArpState,
    pub osc_c: crate::engine::osc::OscBase,
    pub osc_d: crate::engine::osc::OscBase,
    pub oscx: [crate::engine::osc::OscExtra; 4],
    pub joy_x: f32,
    pub joy_y: f32,
    pub joy_xsrc: u8,
    pub joy_ysrc: u8,
    pub content: ContentRefs,
    pub modules: ModuleTree,
    /// Per-osc Serum wavetable path (resolved to a runtime bank index at load).
    #[serde(default)]
    pub osc_wt: [String; 4],
    /// Per-preset coverage notes: features dropped/approximated by the converter.
    #[serde(default)]
    pub coverage: Vec<String>,
    /// Serum folder category (browser grouping).
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub author: String,
}

impl Default for PatchV2 {
    fn default() -> Self {
        let v1 = Patch::default();
        Self {
            schema: PATCH_SCHEMA_V2,
            id: v1.id,
            name: v1.name,
            tags: v1.tags,
            bank_id: v1.bank_id,
            bank_version: v1.bank_version,
            params: v1.params,
            lfo_curve: v1.lfo_curve,
            routes: v1.routes,
            arp: v1.arp,
            osc_c: v1.osc_c,
            osc_d: v1.osc_d,
            oscx: v1.oscx,
            joy_x: v1.joy_x,
            joy_y: v1.joy_y,
            joy_xsrc: v1.joy_xsrc,
            joy_ysrc: v1.joy_ysrc,
            content: ContentRefs::default(),
            modules: ModuleTree::default(),
            osc_wt: Default::default(),
            coverage: Vec::new(),
            category: String::new(),
            author: String::new(),
        }
    }
}

impl PatchV2 {
    /// Lossless lift of a v1 patch into the v2 envelope (content/modules empty).
    pub fn from_v1(p: &Patch) -> Self {
        Self {
            schema: PATCH_SCHEMA_V2,
            id: p.id.clone(),
            name: p.name.clone(),
            tags: p.tags.clone(),
            bank_id: p.bank_id.clone(),
            bank_version: p.bank_version,
            params: p.params.clone(),
            lfo_curve: p.lfo_curve.clone(),
            routes: p.routes,
            arp: p.arp,
            osc_c: p.osc_c,
            osc_d: p.osc_d,
            oscx: p.oscx,
            joy_x: p.joy_x,
            joy_y: p.joy_y,
            joy_xsrc: p.joy_xsrc,
            joy_ysrc: p.joy_ysrc,
            content: ContentRefs::default(),
            modules: ModuleTree::default(),
            osc_wt: Default::default(),
            coverage: Vec::new(),
            category: String::new(),
            author: String::new(),
        }
    }

    /// Project back to the v1 core (drops content/modules; lossless while the
    /// module tree is empty, which holds throughout P2a).
    pub fn to_v1(&self) -> Patch {
        Patch {
            schema: PATCH_SCHEMA,
            id: self.id.clone(),
            name: self.name.clone(),
            tags: self.tags.clone(),
            bank_id: self.bank_id.clone(),
            bank_version: self.bank_version,
            params: self.params.clone(),
            lfo_curve: self.lfo_curve.clone(),
            routes: self.routes,
            arp: self.arp,
            osc_c: self.osc_c,
            osc_d: self.osc_d,
            oscx: self.oscx,
            joy_x: self.joy_x,
            joy_y: self.joy_y,
            joy_xsrc: self.joy_xsrc,
            joy_ysrc: self.joy_ysrc,
        }
    }

    /// Validate + clamp atomically. Reuses the v1 core validation; rejects an
    /// unknown schema. Caller rolls back on Err.
    pub fn validated(mut self) -> Result<Self, String> {
        if self.schema != PATCH_SCHEMA_V2 {
            return Err(format!("unsupported patch schema {}", self.schema));
        }
        let core = self.to_v1().validated()?;
        self.params = core.params;
        self.routes = core.routes;
        self.arp = core.arp;
        self.lfo_curve = core.lfo_curve;
        self.id = core.id;
        self.name = core.name;
        self.bank_id = core.bank_id;
        self.modules.sanitize();
        Ok(self)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Result<Self, String> {
        if s.len() > MAX_PATCH_BYTES {
            return Err("patch too large".into());
        }
        let p: PatchV2 = serde_json::from_str(s).map_err(|e| e.to_string())?;
        p.validated()
    }
}

/// Non-parameter patch state persisted alongside host params (the `#[persist]`
/// document). Holds everything the 146 host params do NOT carry: custom LFO
/// curve, bank identity, internal tempo, content refs and the module tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PatchDoc {
    pub lfo_curve: Vec<(f32, f32)>,
    pub bank_id: String,
    pub bank_version: u32,
    pub tempo_fallback: f32,
    pub content: ContentRefs,
    pub modules: ModuleTree,
}

impl Default for PatchDoc {
    fn default() -> Self {
        Self {
            lfo_curve: Vec::new(),
            bank_id: SEED_BANK.into(),
            bank_version: 1,
            tempo_fallback: 120.,
            content: ContentRefs::default(),
            modules: ModuleTree::default(),
        }
    }
}

impl PatchDoc {
    pub fn from_v1(p: &Patch) -> Self {
        Self {
            lfo_curve: p.lfo_curve.clone(),
            bank_id: p.bank_id.clone(),
            bank_version: p.bank_version,
            tempo_fallback: p.params.tempo_fallback,
            content: ContentRefs::default(),
            modules: ModuleTree::default(),
        }
    }
    pub fn from_v2(p: &PatchV2) -> Self {
        Self {
            lfo_curve: p.lfo_curve.clone(),
            bank_id: p.bank_id.clone(),
            bank_version: p.bank_version,
            tempo_fallback: p.params.tempo_fallback,
            content: p.content.clone(),
            modules: p.modules.clone(),
        }
    }

    /// Clamp/validate persisted state to the physical domain (mirrors the v1
    /// sanitize convention): tempo to [30,300] (non-finite → 120), drop an
    /// invalid custom curve. Guards against corrupted/hand-edited state blobs.
    pub fn sanitize(&mut self) {
        if !self.tempo_fallback.is_finite() {
            self.tempo_fallback = 120.;
        }
        self.tempo_fallback = self.tempo_fallback.clamp(30., 300.);
        let c = &self.lfo_curve;
        let ok = c.is_empty()
            || (c.len() >= 2
                && c.len() <= 32
                && (c[0].1 - c[c.len() - 1].1).abs() <= 1e-4
                && c.windows(2).all(|w| {
                    w[1].0 > w[0].0
                        && w[0].1.abs() <= 1.
                        && w[1].1.abs() <= 1.
                        && w[0].0.is_finite()
                        && w[1].0.is_finite()
                }));
        if !ok {
            self.lfo_curve.clear();
        }
        self.modules.sanitize();
    }

    /// Merge the persisted non-param state into a v1 patch (GUI Save path).
    pub fn apply_to_v1(&self, p: &mut Patch) {
        p.lfo_curve = self.lfo_curve.clone();
        p.bank_id = self.bank_id.clone();
        p.bank_version = self.bank_version;
        p.params.tempo_fallback = self.tempo_fallback;
    }
}

fn apply_map(p: &mut SoundParams, map: &BTreeMap<String, f64>) {
    macro_rules! setf { ($id:expr, $f:ident) => { if let Some(v) = map.get($id) { p.$f = *v as f32; } }; }
    macro_rules! setb { ($id:expr, $f:ident) => { if let Some(v) = map.get($id) { p.$f = *v != 0.0; } }; }
    macro_rules! setu { ($id:expr, $f:ident) => { if let Some(v) = map.get($id) { p.$f = *v as u8; } }; }
    setf!("shape", shape); setf!("attack", attack); setf!("release", release);
    setf!("tone", tone); setf!("level", level); setf!("env_decay", env_decay);
    setf!("env_sustain", env_sustain); setu!("filter_mode", filter_mode);
    setf!("filter_resonance", filter_resonance); setf!("filter_drive", filter_drive);
    setf!("filter_mix", filter_mix); setb!("lfo_on", lfo_on); setu!("lfo_shape", lfo_shape);
    setf!("lfo_hz", lfo_hz); setf!("lfo_phase", lfo_phase); setf!("lfo_smooth", lfo_smooth);
    setb!("a_on", a_on); setf!("a_oct", a_oct); setf!("a_semi", a_semi); setf!("a_fine", a_fine);
    setf!("a_warp", a_warp); setu!("a_uni", a_uni); setf!("a_gain", a_gain);
    setb!("b_on", b_on); setf!("b_oct", b_oct); setf!("b_semi", b_semi); setf!("b_fine", b_fine);
    setf!("b_warp", b_warp); setu!("b_uni", b_uni); setf!("b_gain", b_gain);
}

/// Embedded factory recovery asset (tracked source data; never reads `latest`).
const FACTORY_JSON: &str = include_str!("../assets/factory/tide-tuned-20261129.json");

#[derive(Deserialize)]
struct FactoryFile {
    bank_id: String,
    presets: Vec<FactoryPreset>,
}
#[derive(Deserialize)]
struct FactoryPreset {
    name: String,
    tag: String,
    bank: String,
    physical: FactoryPhysical,
}
#[derive(Deserialize)]
struct FactoryPhysical {
    shape: f32,
    attack_ms: f32,
    release_ms: f32,
    tone_hz: f32,
    level: f32,
}

/// Load the 13 legacy factory patches (Init seed + 12 tuned). Retained for the
/// v1 migration path/tests; the live browser uses the Serum factory bank.
pub fn factory_patches() -> Vec<Patch> {
    let file: FactoryFile = match serde_json::from_str(FACTORY_JSON) {
        Ok(f) => f,
        Err(_) => return vec![Patch::default()],
    };
    let mut out = Vec::new();
    for (i, fp) in file.presets.iter().enumerate() {
        let v = [fp.physical.shape, fp.physical.attack_ms, fp.physical.release_ms, fp.physical.tone_hz, fp.physical.level];
        let bank = if i == 0 { SEED_BANK.to_string() } else { file.bank_id.clone() };
        let mut p = Patch::from_legacy5(&fp.name, &v, &bank);
        p.tags = vec![fp.tag.clone()];
        p.bank_version = 1;
        out.push(p);
    }
    out
}

const SERUM_BANK_JSON: &str = include_str!("../assets/factory/serum2/bank.json");

#[derive(Deserialize)]
struct SerumBankFile {
    #[allow(dead_code)]
    bank_id: String,
    presets: Vec<PatchV2>,
}

/// A clean neutral Init (the sole init preset; Serum's factory INIT templates
/// are multisample-based, so Tide uses a neutral wavetable init).
pub fn serum_init() -> PatchV2 {
    let mut p = PatchV2::default();
    p.id = "init".into();
    p.name = "Init".into();
    p.tags = vec!["Init".into()];
    p.category = "Template".into();
    p
}

/// Load the Serum factory bank (626 converted presets) + a neutral Init first.
/// Off-RT, bounded. Falls back to Init alone if the embedded bank is unreadable.
pub fn factory_patches_v2() -> Vec<PatchV2> {
    let mut out = vec![serum_init()];
    if let Ok(file) = serde_json::from_str::<SerumBankFile>(SERUM_BANK_JSON) {
        out.extend(file.presets);
    }
    out
}

/// Browser category filter (Serum folder categories; "" = All).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category { All, Pads, Keys, Bass, Leads, Textures }
impl Category {
    pub fn matches(self, tags: &[String]) -> bool {
        match self {
            Category::All => true,
            Category::Pads => tags.iter().any(|t| t == "Pads" || t == "Pad"),
            Category::Keys => tags.iter().any(|t| t == "Keys"),
            Category::Bass => tags.iter().any(|t| t == "Bass"),
            Category::Leads => tags.iter().any(|t| t == "Lead" || t == "Leads"),
            Category::Textures => tags.iter().any(|t| t == "Textures"),
        }
    }
}

/// Preset browser state: Serum factory list (Patch v2), search/category filter,
/// favorites (separate metadata), current selection by stable ID, dirty marker.
/// Navigation wraps the filtered list; changing query/category alone never loads.
pub struct Browser {
    pub presets: Vec<PatchV2>,
    pub favorites: Vec<String>,
    pub query: String,
    /// Selected Serum category ("" = All).
    pub category: String,
    pub current_id: Option<String>,
    pub dirty: bool,
}

impl Browser {
    pub fn new() -> Self {
        let presets = factory_patches_v2();
        let current_id = presets.first().map(|p| p.id.clone());
        Self { presets, favorites: Vec::new(), query: String::new(), category: String::new(), current_id, dirty: false }
    }
    /// Build a browser from an explicit preset list (e.g. a scanned folder).
    /// Falls back to the embedded factory bank if the list is empty. The neutral
    /// Init patch is always present (it is embedded, not a folder file).
    pub fn with_presets(mut presets: Vec<PatchV2>) -> Self {
        if presets.is_empty() {
            presets = factory_patches_v2();
        }
        if !presets.iter().any(|p| p.id == "init") {
            presets.insert(0, serum_init());
        }
        let current_id = presets.first().map(|p| p.id.clone());
        Self { presets, favorites: Vec::new(), query: String::new(), category: String::new(), current_id, dirty: false }
    }
    /// Distinct categories present (for the browser pills), sorted.
    pub fn categories(&self) -> Vec<String> {
        let mut c: Vec<String> = self.presets.iter().map(|p| p.category.clone()).filter(|c| !c.is_empty()).collect();
        c.sort();
        c.dedup();
        c
    }
    pub fn filtered(&self) -> Vec<&PatchV2> {
        let q = self.query.to_lowercase();
        self.presets.iter().filter(|p| {
            (self.category.is_empty() || p.category == self.category)
                && (q.is_empty() || p.name.to_lowercase().contains(&q) || p.tags.iter().any(|t| t.to_lowercase().contains(&q)))
        }).collect()
    }
    fn current_index(&self) -> Option<usize> {
        let id = self.current_id.as_ref()?;
        self.filtered().iter().position(|p| &p.id == id)
    }
    /// Move to next/prev in the filtered list (wraps). Returns the new current
    /// patch id, or None if the filtered list is empty. Does NOT mark dirty.
    pub fn navigate(&mut self, forward: bool) -> Option<String> {
        let list = self.filtered();
        if list.is_empty() { return None; }
        let idx = self.current_index().unwrap_or(0);
        let n = list.len();
        let next = if forward { (idx + 1) % n } else { (idx + n - 1) % n };
        let id = list[next].id.clone();
        self.current_id = Some(id.clone());
        Some(id)
    }
    pub fn select(&mut self, id: &str) -> bool {
        if self.presets.iter().any(|p| p.id == id) {
            self.current_id = Some(id.into());
            true
        } else { false }
    }
    pub fn current(&self) -> Option<&PatchV2> {
        self.presets.iter().find(|p| Some(&p.id) == self.current_id.as_ref())
    }
    pub fn toggle_favorite(&mut self, id: &str) {
        if let Some(pos) = self.favorites.iter().position(|f| f == id) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(id.into());
        }
    }
    pub fn is_favorite(&self, id: &str) -> bool { self.favorites.iter().any(|f| f == id) }
    pub fn mark_dirty(&mut self) { self.dirty = true; }
    pub fn clear_dirty(&mut self) { self.dirty = false; }
    /// Add a user patch (Save As) with a unique id; never overwrites factory.
    pub fn save_as(&mut self, mut patch: PatchV2, base_name: &str) -> Result<String, String> {
        let mut name = base_name.to_string();
        let mut id = name.to_lowercase().replace(' ', "-");
        let mut n = 1;
        while self.presets.iter().any(|p| p.id == id) {
            n += 1;
            name = format!("{} {}", base_name, n);
            id = format!("{}-{}", base_name.to_lowercase().replace(' ', "-"), n);
        }
        patch.id = id.clone();
        patch.name = name;
        patch.schema = PATCH_SCHEMA_V2;
        let patch = patch.validated()?;
        self.presets.push(patch);
        self.current_id = Some(id.clone());
        self.dirty = false;
        Ok(id)
    }
}

/// Atomic save: write temp sibling then replace. Off-RT. Factory is read-only.
pub fn save_patch_atomic(path: &std::path::Path, patch: &Patch) -> Result<(), String> {
    let json = patch.to_json();
    if json.len() > MAX_PATCH_BYTES { return Err("patch too large".into()); }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| { let _ = std::fs::remove_file(&tmp); e.to_string() })?;
    Ok(())
}

/// Bounded load + validate; on any failure return Err and leave state untouched.
pub fn load_patch(path: &std::path::Path) -> Result<Patch, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() as usize > MAX_PATCH_BYTES { return Err("patch too large".into()); }
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Patch::from_json(&s)
}
#[cfg(test)]
mod v2_tests {
    use super::*;

    #[test]
    fn v2_roundtrip_deterministic() {
        let p = PatchV2::from_v1(&factory_patches()[3]);
        let j = p.to_json();
        let q = PatchV2::from_json(&j).unwrap();
        assert_eq!(p, q);
        assert_eq!(j, q.to_json());
    }

    #[test]
    fn with_presets_includes_init_and_list() {
        let one = factory_patches_v2().into_iter().find(|p| p.id != "init").unwrap();
        let b = Browser::with_presets(vec![one.clone()]);
        assert_eq!(b.presets.len(), 2, "Init + the provided preset");
        assert!(b.presets.iter().any(|p| p.id == "init"));
        assert!(b.presets.iter().any(|p| p.id == one.id));
        // empty falls back to the full factory bank.
        let empty = Browser::with_presets(Vec::new());
        assert!(empty.presets.len() >= 600);
    }

    #[test]
    fn v1_to_v2_lossless_core() {
        let v1 = factory_patches()[5].clone();
        let v2 = PatchV2::from_v1(&v1);
        assert_eq!(v2.schema, PATCH_SCHEMA_V2);
        assert_eq!(v2.params, v1.params);
        assert_eq!(v2.routes, v1.routes);
        assert_eq!(v2.arp, v1.arp);
        assert_eq!(v2.osc_c, v1.osc_c);
        assert_eq!(v2.osc_d, v1.osc_d);
        assert_eq!(v2.oscx, v1.oscx);
        assert_eq!(v2.joy_x, v1.joy_x);
        assert_eq!(v2.joy_y, v1.joy_y);
        assert_eq!(v2.joy_xsrc, v1.joy_xsrc);
        assert_eq!(v2.joy_ysrc, v1.joy_ysrc);
        assert_eq!(v2.tags, v1.tags);
        assert_eq!(v2.bank_version, v1.bank_version);
        assert_eq!(v2.id, v1.id);
        assert_eq!(v2.name, v1.name);
        assert_eq!(v2.lfo_curve, v1.lfo_curve);
        let back = v2.to_v1();
        assert_eq!(back.params, v1.params);
        assert_eq!(back.routes, v1.routes);
        assert_eq!(back.arp, v1.arp);
        assert_eq!(back.joy_y, v1.joy_y);
        assert_eq!(back.tags, v1.tags);
    }

    #[test]
    fn v2_content_modules_default_empty() {
        let v2 = PatchV2::from_v1(&Patch::default());
        assert!(v2.content.wavetables.is_empty());
        assert!(v2.content.samples.is_empty());
        assert!(v2.content.impulses.is_empty());
        assert!(v2.content.sfz.is_empty());
        assert!(v2.modules.is_empty());
    }

    #[test]
    fn v2_rejects_bad_schema() {
        let mut v2 = PatchV2::from_v1(&Patch::default());
        v2.schema = 99;
        assert!(v2.validated().is_err());
    }

    #[test]
    fn v2_from_json_bounded() {
        let big = "x".repeat(MAX_PATCH_BYTES + 1);
        assert!(PatchV2::from_json(&big).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_has_13_real_presets() {
        // Legacy v1 factory retained for the migration path.
        let f = factory_patches();
        assert_eq!(f.len(), 13);
        assert_eq!(f[0].name, "Init");
        assert_eq!(f[0].bank_id, SEED_BANK);
        assert_eq!(f[1].bank_id, TUNED_BANK);
        assert_eq!(f[1].name, "Bass I");
    }

    #[test]
    fn factory_serum_bank_has_626_plus_init() {
        let f = factory_patches_v2();
        assert_eq!(f.len(), 627);
        assert_eq!(f[0].name, "Init");
        assert_eq!(f[0].id, "init");
        assert_eq!(f[0].schema, PATCH_SCHEMA_V2);
        // every factory preset carries a category + coverage list
        assert!(f[1..].iter().all(|p| !p.category.is_empty()));
        // no duplicate ids
        let mut ids: Vec<&str> = f.iter().map(|p| p.id.as_str()).collect();
        ids.sort(); ids.dedup();
        assert_eq!(ids.len(), 627);
        // at least one preset references a Serum wavetable
        assert!(f.iter().any(|p| !p.osc_wt[0].is_empty()));
    }

    #[test]
    fn legacy5_migration_neutral_defaults() {
        let p = Patch::from_legacy5("Bass I", &[0.22, 6., 95., 1450., 0.78], TUNED_BANK);
        assert!((p.params.shape - 0.22).abs() < 1e-6);
        assert!((p.params.attack - 6.).abs() < 1e-6);
        assert!(!p.params.b_on); // new fields neutral
        assert!(!p.params.reverb_on);
        assert!(!p.routes[0].enabled);
        assert_eq!(p.params.pitch_range, 2);
    }

    #[test]
    fn legacy_enabled_lfo_migrates_to_route0_once() {
        let mut m = BTreeMap::new();
        m.insert("lfo_on".to_string(), 1.0);
        m.insert("tone".to_string(), 3000.0);
        let p = Patch::from_legacy_map("Old", &m, SEED_BANK);
        assert!(p.routes[0].enabled);
        assert_eq!(p.routes[0].source, 0); // Lfo1
        assert_eq!(p.routes[0].dest, 6); // Cutoff
        assert!((p.routes[0].depth - 0.25).abs() < 1e-6); // +/-0.5 oct
        assert!(!p.routes[1].enabled);
        // neutral new state has no hidden route
        let q = Patch::from_legacy_map("New", &BTreeMap::new(), SEED_BANK);
        assert!(!q.routes[0].enabled);
    }

    #[test]
    fn json_roundtrip_deterministic() {
        let p = factory_patches()[3].clone();
        let j1 = p.to_json();
        let q = Patch::from_json(&j1).unwrap();
        assert_eq!(p, q);
        assert_eq!(j1, q.to_json());
    }

    #[test]
    fn invalid_patch_rejected_atomically() {
        let mut p = Patch::default();
        p.schema = 99;
        assert!(p.validated().is_err());
        let mut q = Patch::default();
        q.routes[0].depth = 5.0;
        assert!(q.validated().is_err());
        let mut r = Patch::default();
        r.bank_id = "bogus".into();
        assert!(r.validated().is_err());
        let mut c = Patch::default();
        c.lfo_curve = vec![(0., 0.), (1., 0.5)]; // endpoints differ
        assert!(c.validated().is_err());
        // oversized input rejected
        let big = "x".repeat(MAX_PATCH_BYTES + 1);
        assert!(Patch::from_json(&big).is_err());
    }

    #[test]
    fn sanitize_clamps_nonfinite_and_out_of_range() {
        let mut p = SoundParams::default();
        p.tone = f32::NAN;
        p.level = 5.0;
        p.pitch_range = 99;
        let fixed = p.sanitize();
        assert!(fixed);
        assert!((p.tone - 6000.).abs() < 1e-3);
        assert!((p.level - 1.0).abs() < 1e-6);
        assert_eq!(p.pitch_range, 2);
    }

    #[test]
    fn module_tree_sanitize_clamps_hostile_state() {
        // I4: a corrupt module tree must not poison the audio path with NaN.
        let mut m = ModuleTree::default();
        m.envs[1].sustain = f32::NAN;
        m.envs[2].attack = f32::INFINITY;
        m.lfos[1].rate = f32::NAN;
        m.lfos[2].phase = f32::INFINITY;
        m.lfos[3].div = 200;
        m.routes_extra.push(Route { enabled: true, source: 200, dest: 6, depth: 0.5 });
        m.routes_extra.push(Route { enabled: true, source: 0, dest: 6, depth: f32::NAN });
        m.sanitize();
        assert!(m.envs[1].sustain.is_finite());
        assert!(m.envs[2].attack.is_finite());
        assert!(m.lfos[1].rate.is_finite());
        assert!(m.lfos[2].phase.is_finite());
        assert!(m.lfos[3].div <= 6);
        assert!(!m.routes_extra[0].enabled, "out-of-range source disabled");
        assert!(!m.routes_extra[1].enabled, "NaN depth disabled");
    }

    #[test]
    fn fx_rack_sanitize_clamps_hostile_values() {
        // I3: finite hostile values must be domain-clamped (no overflow/NaN).
        let mut m = ModuleTree::default();
        m.fx_rack.push(crate::fx::FxUnitConfig { kind: 1, on: true, mix: 1.0, p: [-20.0, 4.0, 1.0, 50.0, 1e38, 0.0, 0.0, 0.0] }); // makeup 1e38
        m.fx_rack.push(crate::fx::FxUnitConfig { kind: 2, on: true, mix: 1.0, p: [1e38, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] }); // drive 1e38
        m.fx_rack.push(crate::fx::FxUnitConfig { kind: 0, on: true, mix: 1.0, p: [1e38, 1000.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] }); // EQ gain 1e38
        m.sanitize();
        assert!(m.fx_rack[0].p[4] <= 24.0, "makeup clamped");
        assert!(m.fx_rack[1].p[0] <= 1.0, "drive clamped");
        assert!(m.fx_rack[2].p[0] <= 24.0, "EQ gain clamped");
    }

    #[test]
    fn browser_filter_search_navigate_wraps() {
        let mut b = Browser::new();
        assert_eq!(b.filtered().len(), 627);
        b.category = "Bass".into();
        assert!(b.filtered().len() > 50);
        assert!(b.filtered().iter().all(|p| p.category == "Bass"));
        b.query = "808".into();
        assert!(b.filtered().iter().all(|p| p.name.to_lowercase().contains("808")));
        b.query.clear(); b.category = String::new();
        b.select("init");
        let n1 = b.navigate(true).unwrap();
        assert_ne!(n1, "init");
        let back = b.navigate(false).unwrap();
        assert_eq!(back, "init");
        // wrap from first prev -> last
        b.select("init");
        let last = b.navigate(false).unwrap();
        assert_ne!(last, "init");
        // category/search change alone does not load
        let cur = b.current_id.clone();
        b.category = "Pad".into();
        assert_eq!(b.current_id, cur);
    }

    #[test]
    fn browser_empty_filter_navigation_none() {
        let mut b = Browser::new();
        b.query = "zzzznomatch".into();
        assert!(b.filtered().is_empty());
        assert!(b.navigate(true).is_none());
    }

    #[test]
    fn favorites_separate_and_save_as_unique() {
        let mut b = Browser::new();
        let first_id = b.presets[1].id.clone();
        b.toggle_favorite(&first_id);
        assert!(b.is_favorite(&first_id));
        // favorites not in patch json
        let j = b.presets[1].to_json();
        assert!(!j.contains("favorite"));
        b.toggle_favorite(&first_id);
        assert!(!b.is_favorite(&first_id));
        let p = PatchV2::default();
        let id1 = b.save_as(p.clone(), "My Sound").unwrap();
        let id2 = b.save_as(p, "My Sound").unwrap();
        assert_ne!(id1, id2); // unique, no silent overwrite
        assert_eq!(b.presets.len(), 629);
    }

    #[test]
    fn atomic_save_load_roundtrip_and_failure_retains() {
        let dir = std::env::temp_dir().join(format!("tide-patch-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.json");
        let p = factory_patches()[5].clone();
        save_patch_atomic(&path, &p).unwrap();
        let q = load_patch(&path).unwrap();
        assert_eq!(p, q);
        assert!(!path.with_extension("json.tmp").exists());
        // invalid file -> Err, no panic
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(load_patch(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
