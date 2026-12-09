//! Fixed macros + bounded eight-row modulation matrix (Prompt 13).
//! No heap graph, no cycles (destinations are never sources/macros), no
//! per-voice global LFO advancement. Base values stay immutable; effective
//! values are computed per sample by summing contributions in the proper
//! domain and clamping ONCE at the final physical range.

use nice_plug::params::enums::Enum;

/// Matrix modulation sources (typed, stable serialized ids).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Enum)]
pub enum ModSource {
    #[default]
    #[id = "lfo1"]
    Lfo1,
    #[id = "motion"]
    Motion,
    #[id = "tone"]
    Tone,
    #[id = "space"]
    Space,
    #[id = "texture"]
    Texture,
    #[id = "modwheel"]
    ModWheel,
    // P5: Serum-parity sources (appended; original six ids preserved).
    #[id = "env1"]
    Env1,
    #[id = "env2"]
    Env2,
    #[id = "env3"]
    Env3,
    #[id = "env4"]
    Env4,
    #[id = "lfo2"]
    Lfo2,
    #[id = "lfo3"]
    Lfo3,
    #[id = "lfo4"]
    Lfo4,
    #[id = "lfo5"]
    Lfo5,
    #[id = "lfo6"]
    Lfo6,
    #[id = "lfo7"]
    Lfo7,
    #[id = "lfo8"]
    Lfo8,
    #[id = "lfo9"]
    Lfo9,
    #[id = "lfo10"]
    Lfo10,
    #[id = "macro5"]
    Macro5,
    #[id = "macro6"]
    Macro6,
    #[id = "macro7"]
    Macro7,
    #[id = "macro8"]
    Macro8,
    #[id = "note"]
    Note,
    #[id = "velocity"]
    Velocity,
    #[id = "aftertouch"]
    Aftertouch,
    #[id = "random"]
    Random,
}

/// Number of typed modulation sources (validation bound).
pub const MOD_SOURCE_COUNT: u8 = 27;
/// Number of typed modulation destinations (validation bound).
pub const MOD_DEST_COUNT: u8 = 20;

/// Safe u8-index -> typed source (clamped; used for patch-state matrix rows).
pub fn source_from_index(i: u8) -> ModSource {
    ModSource::from_index((i as usize).min(MOD_SOURCE_COUNT as usize - 1))
}
/// Safe u8-index -> typed destination (clamped).
pub fn dest_from_index(i: u8) -> ModDest {
    ModDest::from_index((i as usize).min(MOD_DEST_COUNT as usize - 1))
}

/// Matrix modulation destinations (typed, stable serialized ids). Discrete
/// enums/booleans/bank/unison are intentionally NOT modulatable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Enum)]
pub enum ModDest {
    #[default]
    #[id = "a-pos"]
    APos,
    #[id = "b-pos"]
    BPos,
    #[id = "a-warp"]
    AWarp,
    #[id = "b-warp"]
    BWarp,
    #[id = "a-gain"]
    AGain,
    #[id = "b-gain"]
    BGain,
    #[id = "cutoff"]
    Cutoff,
    #[id = "res"]
    Res,
    #[id = "drive"]
    Drive,
    #[id = "filter-mix"]
    FilterMix,
    #[id = "chorus-rate"]
    ChorusRate,
    #[id = "chorus-depth"]
    ChorusDepth,
    #[id = "chorus-mix"]
    ChorusMix,
    #[id = "delay-time"]
    DelayTime,
    #[id = "delay-feedback"]
    DelayFeedback,
    #[id = "delay-mix"]
    DelayMix,
    #[id = "reverb-size"]
    ReverbSize,
    #[id = "reverb-damp"]
    ReverbDamp,
    #[id = "reverb-mix"]
    ReverbMix,
    #[id = "release"]
    Release,
}

impl ModDest {
    /// Maximum signed offset for depth=1 in the destination's native domain.
    /// Pitch/time destinations use octaves (log domain); others linear.
    pub fn max_offset(self) -> f32 {
        match self {
            ModDest::APos | ModDest::BPos => 0.25,
            ModDest::AWarp | ModDest::BWarp => 0.5,
            ModDest::AGain | ModDest::BGain => 0.5,
            ModDest::Cutoff => 2.0, // octaves
            ModDest::Res | ModDest::FilterMix | ModDest::ChorusDepth | ModDest::ChorusMix
            | ModDest::DelayMix | ModDest::ReverbSize | ModDest::ReverbDamp | ModDest::ReverbMix => 0.5,
            ModDest::Drive => 12.0, // dB
            ModDest::ChorusRate => 1.0, // octave
            ModDest::DelayTime => 250.0, // ms
            ModDest::DelayFeedback => 0.35,
            ModDest::Release => 2.0, // octaves (multiplicative)
        }
    }
    /// True if the destination accumulates in the logarithmic (octave) domain.
    pub fn is_log(self) -> bool {
        matches!(self, ModDest::Cutoff | ModDest::ChorusRate | ModDest::Release)
    }
}

/// One indexed matrix row as delivered per sample (plain numeric snapshot).
#[derive(Debug, Clone, Copy)]
pub struct ModRouteSample {
    pub enabled: bool,
    pub source: ModSource,
    pub dest: ModDest,
    pub depth: f32, // -1..1
}

impl Default for ModRouteSample {
    fn default() -> Self {
        Self { enabled: false, source: ModSource::Lfo1, dest: ModDest::Cutoff, depth: 0.0 }
    }
}

/// Base + macro + wheel inputs needed to evaluate sources and fixed macro routes.
#[derive(Debug, Clone, Copy)]
pub struct ModInputs {
    pub lfo: f32,          // bipolar -1..1 (LFO1)
    pub macro_motion: f32, // 0..1 (Macro1)
    pub macro_tone: f32,   // Macro2
    pub macro_space: f32,  // Macro3
    pub macro_texture: f32,// Macro4
    pub mod_wheel: f32,    // 0..1 transient
    // P5: Serum-parity source values.
    pub lfos: [f32; 10],   // LFO1-10 bipolar -1..1 (lfos[0] == lfo)
    pub envs: [f32; 4],    // ENV1-4 unipolar 0..1
    pub macros5_8: [f32; 4], // Macro5-8 0..1
    pub note: f32,         // keytrack 0..1
    pub velocity: f32,     // 0..1
    pub aftertouch: f32,   // 0..1
    pub random: f32,       // 0..1 per-note random
}

impl Default for ModInputs {
    fn default() -> Self {
        Self {
            lfo: 0.0, macro_motion: 0.0, macro_tone: 0.0, macro_space: 0.0,
            macro_texture: 0.0, mod_wheel: 0.0,
            lfos: [0.0; 10], envs: [0.0; 4], macros5_8: [0.0; 4],
            note: 0.0, velocity: 0.0, aftertouch: 0.0, random: 0.0,
        }
    }
}

impl ModInputs {
    pub fn motion_eff(&self) -> f32 {
        (self.macro_motion + 0.5 * self.mod_wheel).clamp(0.0, 1.0)
    }
    pub fn source_value(&self, s: ModSource) -> f32 {
        match s {
            ModSource::Lfo1 => self.lfo,
            ModSource::Motion => self.macro_motion,
            ModSource::Tone => self.macro_tone,
            ModSource::Space => self.macro_space,
            ModSource::Texture => self.macro_texture,
            ModSource::ModWheel => self.mod_wheel,
            ModSource::Env1 => self.envs[0],
            ModSource::Env2 => self.envs[1],
            ModSource::Env3 => self.envs[2],
            ModSource::Env4 => self.envs[3],
            ModSource::Lfo2 => self.lfos[1],
            ModSource::Lfo3 => self.lfos[2],
            ModSource::Lfo4 => self.lfos[3],
            ModSource::Lfo5 => self.lfos[4],
            ModSource::Lfo6 => self.lfos[5],
            ModSource::Lfo7 => self.lfos[6],
            ModSource::Lfo8 => self.lfos[7],
            ModSource::Lfo9 => self.lfos[8],
            ModSource::Lfo10 => self.lfos[9],
            ModSource::Macro5 => self.macros5_8[0],
            ModSource::Macro6 => self.macros5_8[1],
            ModSource::Macro7 => self.macros5_8[2],
            ModSource::Macro8 => self.macros5_8[3],
            ModSource::Note => self.note,
            ModSource::Velocity => self.velocity,
            ModSource::Aftertouch => self.aftertouch,
            ModSource::Random => self.random,
        }
    }
}

/// Per-destination accumulated matrix offsets (native domain; log for pitch/time).
#[derive(Debug, Clone, Copy, Default)]
pub struct MatrixSum {
    pub a_pos: f32,
    pub b_pos: f32,
    pub a_warp: f32,
    pub b_warp: f32,
    pub a_gain: f32,
    pub b_gain: f32,
    pub cutoff_oct: f32,
    pub res: f32,
    pub drive_db: f32,
    pub filter_mix: f32,
    pub chorus_rate_oct: f32,
    pub chorus_depth: f32,
    pub chorus_mix: f32,
    pub delay_time_ms: f32,
    pub delay_feedback: f32,
    pub delay_mix: f32,
    pub reverb_size: f32,
    pub reverb_damp: f32,
    pub reverb_mix: f32,
    pub release_oct: f32,
}

impl MatrixSum {
    pub fn add(&mut self, dest: ModDest, v: f32) {
        match dest {
            ModDest::APos => self.a_pos += v,
            ModDest::BPos => self.b_pos += v,
            ModDest::AWarp => self.a_warp += v,
            ModDest::BWarp => self.b_warp += v,
            ModDest::AGain => self.a_gain += v,
            ModDest::BGain => self.b_gain += v,
            ModDest::Cutoff => self.cutoff_oct += v,
            ModDest::Res => self.res += v,
            ModDest::Drive => self.drive_db += v,
            ModDest::FilterMix => self.filter_mix += v,
            ModDest::ChorusRate => self.chorus_rate_oct += v,
            ModDest::ChorusDepth => self.chorus_depth += v,
            ModDest::ChorusMix => self.chorus_mix += v,
            ModDest::DelayTime => self.delay_time_ms += v,
            ModDest::DelayFeedback => self.delay_feedback += v,
            ModDest::DelayMix => self.delay_mix += v,
            ModDest::ReverbSize => self.reverb_size += v,
            ModDest::ReverbDamp => self.reverb_damp += v,
            ModDest::ReverbMix => self.reverb_mix += v,
            ModDest::Release => self.release_oct += v,
        }
    }
}

/// Validate a row: depth in -1..1, source/dest are supported typed variants
/// (enums guarantee validity), and destination is never a source/macro knob.
pub fn validate_route(r: &ModRouteSample) -> bool {
    r.depth.is_finite() && r.depth >= -1.0 && r.depth <= 1.0
}
/// Migrate a legacy saved enabled-LFO state into explicit visible row 0
/// (±0.5 octave cutoff) exactly once, when the old schema lacks routes.
/// depth 0.25 × cutoff max_offset 2 oct = 0.5 oct (matches the removed hidden
/// route). New Init slots stay disabled; never double-applies.
pub fn migrate_legacy_lfo_route(rows: &mut [ModRouteSample; 8], legacy_lfo_on: bool) {
    rows[0] = ModRouteSample {
        enabled: legacy_lfo_on,
        source: ModSource::Lfo1,
        dest: ModDest::Cutoff,
        depth: 0.25,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_eff_clamps_and_wheel_adds() {
        let mut mi = ModInputs { macro_motion: 0.8, mod_wheel: 0.6, ..Default::default() };
        assert!((mi.motion_eff() - 1.0).abs() < 1e-6); // 0.8+0.3 clamped to 1
        mi.macro_motion = 0.2; mi.mod_wheel = 0.0;
        assert!((mi.motion_eff() - 0.2).abs() < 1e-6);
    }

    #[test]
    fn expanded_sources_map_to_values() {
        let mut mi = ModInputs::default();
        mi.envs = [0.1, 0.2, 0.3, 0.4];
        mi.lfos = [0.0, -0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9];
        mi.macros5_8 = [0.6, 0.7, 0.8, 0.9];
        mi.note = 0.5; mi.velocity = 0.25; mi.aftertouch = 0.75; mi.random = 0.33;
        assert!((mi.source_value(ModSource::Env1) - 0.1).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Env4) - 0.4).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Lfo2) + 0.5).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Lfo10) - 0.9).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Macro5) - 0.6).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Macro8) - 0.9).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Note) - 0.5).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Velocity) - 0.25).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Aftertouch) - 0.75).abs() < 1e-6);
        assert!((mi.source_value(ModSource::Random) - 0.33).abs() < 1e-6);
    }

    #[test]
    fn source_count_matches_enum() {
        // 6 legacy + 4 env + 9 lfo + 4 macro + 4 perf = 27
        assert_eq!(MOD_SOURCE_COUNT, 27);
        assert!((ModSource::Random as u8) < MOD_SOURCE_COUNT);
    }

    #[test]
    fn route_validation_rejects_out_of_range_depth() {
        let mut r = ModRouteSample { enabled: true, source: ModSource::Lfo1, dest: ModDest::Cutoff, depth: 0.5 };
        assert!(validate_route(&r));
        r.depth = 1.5; assert!(!validate_route(&r));
        r.depth = -1.5; assert!(!validate_route(&r));
        r.depth = f32::NAN; assert!(!validate_route(&r));
    }

    #[test]
    fn migration_sets_half_octave_row0() {
        let mut rows = [ModRouteSample::default(); 8];
        migrate_legacy_lfo_route(&mut rows, true);
        assert!(rows[0].enabled && rows[0].dest == ModDest::Cutoff && rows[0].source == ModSource::Lfo1);
        assert!((rows[0].depth * rows[0].dest.max_offset() - 0.5).abs() < 1e-6);
        assert!(!rows[1].enabled);
        migrate_legacy_lfo_route(&mut rows, false);
        assert!(!rows[0].enabled);
    }

    #[test]
    fn log_destinations_are_pitch_time() {
        assert!(ModDest::Cutoff.is_log() && ModDest::ChorusRate.is_log() && ModDest::Release.is_log());
        assert!(!ModDest::Res.is_log() && !ModDest::Drive.is_log());
        assert!((ModDest::Drive.max_offset() - 12.0).abs() < 1e-6);
        assert!((ModDest::DelayTime.max_offset() - 250.0).abs() < 1e-6);
    }
}
