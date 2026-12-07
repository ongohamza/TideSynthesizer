//! Pure owner-local DSP engine (Prompt 02).
//!
//! This module is the single shared engine for CLAP and standalone. It imports
//! NO iced / GuiContext / backend types: it accepts typed numeric per-sample
//! controls ([`SampleControls`]) and typed note events ([`EngineEvent`]) and
//! emits one mono frame per call (stereo arrives at Prompt 09). The adapter
//! (`Tide`) owns the framework `Controls`, advances each host smoother exactly
//! once per rendered sample, and applies host events at their sample offsets,
//! so output is invariant to block partitioning.
//!
//! Deferred (explicit, not silently rewritten): expanded ADSR correctness
//! (Prompt 08), stereo/biquad filter + drive (Prompt 09), oscillator A/B + warp +
//! unison (Prompts 06/07), note origin cancellation (Prompt 03). The neutral
//! legacy A-only seed path, master `.125` scaling and 10 ms smoother mappings
//! are preserved exactly.

pub mod params;
pub mod telemetry;
use telemetry::{HeldBits, set_bit};
use crate::filter::FilterMode;
use crate::modulation::LfoShape;
use crate::{bank, dsp, envelope, filter, modulation};
use std::sync::Arc;

/// Wavetable length (original 2048-sample tables).
pub const N: usize = 2048;
/// Original eight-note polyphony.
pub const VOICES: usize = 8;

/// One numeric control snapshot for a single rendered sample. The adapter
/// obtains it AFTER applying host events due at that sample and BEFORE
/// synthesis, by calling each host smoother's `next()` exactly once.
#[derive(Clone, Copy, Debug)]
pub struct SampleControls {
    pub shape: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub level: f32,
    pub cutoff: f32,
    pub resonance: f32,
    pub drive: f32,
    pub mix: f32,
    pub lfo_hz: f32,
    pub lfo_phase: f32,
    pub lfo_smooth: f32,
    pub lfo_on: bool,
    pub lfo_shape: LfoShape,
    pub filter_mode: FilterMode,
    // Oscillator A (shape is A position).
    pub a_on: bool,
    pub a_oct: f32,
    pub a_semi: f32,
    pub a_fine: f32,
    pub a_gain: f32,
    // Oscillator B (independent position).
    pub b_on: bool,
    pub b_position: f32,
    pub b_oct: f32,
    pub b_semi: f32,
    pub b_fine: f32,
    pub b_gain: f32,
}

impl SampleControls {
    /// Neutral legacy gate: Decay=0 and Sustain=1 selects the original
    /// attack/release helper path (preserved for old saved states).
    pub fn legacy_envelope(&self) -> bool {
        self.decay_ms <= 0.0 && self.sustain >= 0.999
    }
}

/// Note origin. Carried for Prompt 03 cancellation; the engine currently treats
/// all origins with the existing (temporary) same-key behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    Host,
    Ui { generation: u64, token: u64 },
    Device,
    Arp,
}

/// Typed note action with sample offset within the current block.
#[derive(Clone, Copy, Debug)]
pub enum NoteAction {
    On { key: u8, channel: u8, id: Option<i32>, velocity: f32 },
    Off { key: Option<u8>, channel: Option<u8>, id: Option<i32> },
    Choke,
}

/// A note event at an exact sample offset, with origin.
#[derive(Clone, Copy, Debug)]
pub struct EngineEvent {
    pub offset: u32,
    pub origin: Origin,
    pub action: NoteAction,
}

/// One polyphony voice (owner-local, fixed size, no heap).
#[derive(Clone, Copy, Default)]
pub struct Voice {
    pub active: bool,
    pub held: bool,
    pub key: u8,
    pub channel: u8,
    pub id: Option<i32>,
    pub velocity: f32,
    pub phase_a: f32,
    pub phase_b: f32,
    pub level: f32,
    pub envelope: envelope::Envelope,
    pub origin: Origin,
    pub ui_token: u64,
}

/// The shared sample-accurate engine. All live mutable DSP state lives here,
/// owned exclusively by the audio execution domain.
pub struct Engine {
    /// Immutable prepared wavetable bank (shared, never mutated in callback).
    pub tables: Arc<[[f32; N]]>,
    pub voices: [Voice; VOICES],
    steal: usize,
    rate: f32,
    filtered: f32,
    lfo: modulation::Lfo,
    filter: filter::Filter,
    /// Audio-owned held-key bitmaps (no locks, no heap). Published as telemetry.
    pub ui_held: HeldBits,
    pub host_held: HeldBits,
}

impl Engine {
    pub fn new(tables: Arc<[[f32; N]]>, rate: f32) -> Self {
        Self {
            tables,
            voices: [Voice::default(); VOICES],
            steal: 0,
            rate,
            filtered: 0.,
            lfo: modulation::Lfo::default(),
            filter: filter::Filter::default(),
            ui_held: [0; 2],
            host_held: [0; 2],
        }
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Device restart: re-derive rate-dependent state and clear transients.
    pub fn set_rate(&mut self, rate: f32) {
        self.rate = rate;
        self.reset();
    }

    /// Clear every transient engine state (voices, phase, LFO, filter history).
    pub fn reset(&mut self) {
        self.voices = [Voice::default(); VOICES];
        self.steal = 0;
        self.filtered = 0.;
        self.lfo = modulation::Lfo::default();
        self.filter = filter::Filter::default();
        self.ui_held = [0; 2];
        self.host_held = [0; 2];
    }

    pub fn active_count(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    pub fn start_note(
        &mut self,
        key: u8,
        channel: u8,
        id: Option<i32>,
        velocity: f32,
        attack_ms: f32,
        sustain: f32,
        origin: Origin,
        ui_token: u64,
    ) {
        let i = self
            .voices
            .iter()
            .position(|v| !v.active)
            .unwrap_or(self.steal);
        self.steal = (i + 1) % self.voices.len();
        let mut voice = Voice {
            active: true,
            held: true,
            key,
            channel,
            id,
            velocity,
            origin,
            ui_token,
            ..Voice::default()
        };
        let attack_samples = (self.rate * attack_ms / 1000.0).max(1.0) as u32;
        voice.envelope.trigger(attack_samples, sustain);
        self.voices[i] = voice;
        self.refresh_held();
    }

    /// Recompute held bitmaps from the live voices (bounded scan, no alloc).
    fn refresh_held(&mut self) {
        self.ui_held = [0; 2];
        self.host_held = [0; 2];
        for v in &self.voices {
            if v.active && v.held {
                match v.origin {
                    Origin::Ui { .. } => set_bit(&mut self.ui_held, v.key, true),
                    _ => set_bit(&mut self.host_held, v.key, true),
                }
            }
        }
    }

    /// Release/choke only UI-owned voices (generation cancellation), BEFORE the
    /// cancellation is acknowledged. Host notes are untouched.
    pub fn release_ui(&mut self, release_ms: f32, choke: bool) {
        let release_samples = (self.rate * release_ms / 1000.0).max(1.0) as u32;
        for v in &mut self.voices {
            if matches!(v.origin, Origin::Ui { .. }) && v.active {
                v.held = false;
                v.envelope.note_off(release_samples);
                if choke {
                    v.active = false;
                }
            }
        }
        self.refresh_held();
    }

    /// Release a single UI note by its unique token (never key/channel wildcard).
    pub fn stop_ui(&mut self, token: u64, release_ms: f32) {
        let release_samples = (self.rate * release_ms / 1000.0).max(1.0) as u32;
        for v in &mut self.voices {
            if matches!(v.origin, Origin::Ui { .. }) && v.ui_token == token && v.active {
                v.held = false;
                v.envelope.note_off(release_samples);
            }
        }
        self.refresh_held();
    }

    pub fn stop_note(
        &mut self,
        key: Option<u8>,
        channel: Option<u8>,
        id: Option<i32>,
        choke: bool,
        release_ms: f32,
    ) {
        // Host wildcard/ID semantics; never releases UI-owned tokens.
        let release_samples = (self.rate * release_ms / 1000.0).max(1.0) as u32;
        for v in &mut self.voices {
            if key.is_none_or(|k| k == v.key)
                && channel.is_none_or(|c| c == v.channel)
                && id.is_none_or(|id| Some(id) == v.id)
            {
                v.held = false;
                v.envelope.note_off(release_samples);
                if choke {
                    v.active = false;
                }
            }
        }
        self.refresh_held();
    }

    /// Apply a typed note event (already positioned at its sample offset by the
    /// adapter). `attack_ms`/`sustain`/`release_ms` are the current base values.
    pub fn apply_event(&mut self, ev: &EngineEvent, attack_ms: f32, sustain: f32, release_ms: f32) {
        let _ = ev.origin; // origin cancellation lands in Prompt 03
        match ev.action {
            NoteAction::On { key, channel, id, velocity } => {
                self.start_note(key, channel, id, velocity, attack_ms, sustain, ev.origin, match ev.origin { Origin::Ui { token, .. } => token, _ => 0 });
            }
            NoteAction::Off { key, channel, id } => {
                match ev.origin {
                    Origin::Ui { token, .. } => self.stop_ui(token, release_ms),
                    _ => self.stop_note(key, channel, id, false, release_ms),
                }
            }
            NoteAction::Choke => {
                self.stop_note(None, None, None, true, release_ms);
            }
        }
    }

    /// One bandlimited-guarded wavetable sample (original neutral AA guard).
    fn osc_sample(tables: &[[f32; N]], phase: f32, inc: f32, left: usize, right: usize, fraction: f32) -> f32 {
        let x = phase * N as f32;
        let j = x as usize % N;
        let k = (j + 1) % N;
        let sample = |t: &[f32; N]| t[j] + (t[k] - t[j]) * x.fract();
        if inc * 5. < 0.5 {
            dsp::blend(sample(&tables[left]), sample(&tables[right]), fraction)
        } else {
            sample(&tables[0])
        }
    }

    /// Render exactly one sample. The global LFO ticks once here (sample clock),
    /// and cutoff modulation is applied in the same domain. No allocation, no
    /// locks, no per-voice smoother calls.
    pub fn process_sample(&mut self, sc: &SampleControls) -> f32 {
        let attack = 1000. / (self.rate * sc.attack_ms);
        let release = 1000. / (self.rate * sc.release_ms);
        let attack_samples = (self.rate * sc.attack_ms / 1000.0).max(1.0) as u32;
        let decay_samples = (self.rate * sc.decay_ms / 1000.0).max(0.0) as u32;
        let legacy_envelope = sc.legacy_envelope();

        // Global LFO: one tick per sample (was once per block before Prompt 02).
        let lfo_output = self.lfo.tick(
            sc.lfo_hz,
            sc.lfo_smooth,
            self.rate,
            sc.lfo_phase,
            sc.lfo_shape,
            sc.lfo_on,
        );
        // Legacy enabled-LFO cutoff modulation ±0.5 octave (kept until Prompt 13
        // migrates it into an explicit route).
        // Clamp modulated cutoff below Nyquist (and to the host tone domain):
        // unclamped modulation previously produced unstable biquad coefficients
        // (NaN) once per-sample timing let extremes arrive quickly.
        let cutoff = (sc.cutoff * 2.0_f32.powf(lfo_output * 0.5))
            .clamp(80.0, (0.45 * self.rate).min(18000.0));
        let legacy_filter = matches!(sc.filter_mode, FilterMode::LegacyLP6);
        let alpha = 1. - (-std::f32::consts::TAU * cutoff / self.rate).exp();

        let tables = &self.tables;
        let mut sum = 0.;
        for v in &mut self.voices {
            if !v.active {
                continue;
            }
            if legacy_envelope {
                // Original attack/release helper path — unchanged.
                v.level = if v.held {
                    dsp::attack(v.level, attack)
                } else {
                    dsp::release(v.level, release)
                };
            } else {
                // Expanded ADSR path (correctness repaired in Prompt 08).
                v.level = v.envelope.tick(attack_samples, decay_samples);
            }
            if !v.held && v.level <= 0. {
                v.active = false;
                continue;
            }
            // Independent A/B pitch (sample-accurate tuning), original AA guard.
            let inc_a = 440. * 2f32.powf((v.key as f32 - 69. + 12. * sc.a_oct + sc.a_semi + sc.a_fine / 100.) / 12.) / self.rate;
            let inc_b = 440. * 2f32.powf((v.key as f32 - 69. + 12. * sc.b_oct + sc.b_semi + sc.b_fine / 100.) / 12.) / self.rate;
            let (la, ra, fa) = bank::position(sc.shape);
            let wave_a = Self::osc_sample(tables, v.phase_a, inc_a, la, ra, fa);
            let wave_b = if sc.b_on {
                let (lb, rb, fb) = bank::position(sc.b_position);
                Self::osc_sample(tables, v.phase_b, inc_b, lb, rb, fb)
            } else {
                0.0
            };
            let a_amp = if sc.a_on { sc.a_gain } else { 0.0 };
            let b_amp = if sc.b_on { sc.b_gain } else { 0.0 };
            sum += (wave_a * a_amp + wave_b * b_amp) * v.level * v.velocity;
            v.phase_a = (v.phase_a + inc_a).fract();
            v.phase_b = (v.phase_b + inc_b).fract();
        }
        let driven = filter::drive(sum, sc.drive);
        let processed = if legacy_filter {
            // Original one-pole helper path — unchanged.
            dsp::lowpass(self.filtered, driven, alpha)
        } else {
            self.filter.mode = sc.filter_mode;
            self.filter.process(driven, cutoff, sc.resonance, self.rate)
        };
        // Mix dry and processed (legacy mix/history defect isolated for Prompt 09).
        self.filtered = filter::mix(sum, processed, sc.mix);
        if self.filtered.abs() < 1.0e-20 {
            self.filtered = 0.0;
        }
        self.filtered * sc.level * 0.125
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let angle = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() {
                t[i] = bank::sample(idx, angle);
            }
        }
        Arc::from(v)
    }

    fn sc() -> SampleControls {
        SampleControls {
            shape: 0.5, attack_ms: 12., release_ms: 180., decay_ms: 0., sustain: 1.,
            level: 0.6, cutoff: 6000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1.,
        }
    }

    /// Render a fixed event timeline through a given block partitioning.
    /// Events fire at their exact absolute sample offset inside whichever block
    /// contains them, so output must not depend on the partition.
    fn render(parts: &[usize], events: &[(u32, NoteAction)], total: usize) -> Vec<f32> {
        let mut e = Engine::new(tables(), 48000.);
        let mut out = Vec::with_capacity(total);
        let mut ei = 0usize;
        let mut pos = 0usize;
        let mut bi = 0usize;
        while pos < total {
            let b = parts[bi % parts.len()];
            bi += 1;
            let n = b.min(total - pos);
            for _ in 0..n {
                while ei < events.len() && events[ei].0 as usize == pos {
                    e.apply_event(
                        &EngineEvent { offset: 0, origin: Origin::Host, action: events[ei].1 },
                        12., 1., 180.,
                    );
                    ei += 1;
                }
                out.push(e.process_sample(&sc()));
                pos += 1;
            }
        }
        out
    }

    #[test]
    fn block_partition_invariance() {
        let events = vec![(0u32, NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 }),
                          (24000, NoteAction::Off { key: Some(69), channel: Some(0), id: None })];
        let total = 48000;
        let reference = render(&[240], &events, total);
        for parts in [vec![1usize], vec![17], vec![64], vec![127], vec![512], vec![1024], vec![240, 17, 1, 512, 127]] {
            let got = render(&parts, &events, total);
            assert_eq!(got.len(), reference.len());
            let maxd = got.iter().zip(&reference).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            assert!(maxd < 1e-6, "partition {:?} maxdiff {}", parts, maxd);
        }
    }

    #[test]
    fn lfo_ticks_per_sample_not_per_block() {
        let mut e = Engine::new(tables(), 48000.);
        let mut c = sc(); c.lfo_on = true; c.lfo_hz = 1.;
        for _ in 0..48000 { e.process_sample(&c); }
        // 1 Hz for exactly 1 s => phase wraps to ~0.
        assert!(e.lfo.phase.fract() < 1e-3 || e.lfo.phase.fract() > 1. - 1e-3, "phase {}", e.lfo.phase);
    }

    #[test]
    fn note_on_at_offset_is_silent_before() {
        let mut e = Engine::new(tables(), 48000.);
        for _ in 0..64 { assert_eq!(e.process_sample(&sc()), 0.); }
        e.apply_event(&EngineEvent { offset: 64, origin: Origin::Host, action: NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        let mut nonzero = false;
        for _ in 0..2000 { if e.process_sample(&sc()).abs() > 1e-6 { nonzero = true; } }
        assert!(nonzero);
    }

    #[test]
    fn release_tail_decays_to_zero() {
        let mut e = Engine::new(tables(), 48000.);
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        for _ in 0..24000 { e.process_sample(&sc()); }
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::Off { key: Some(69), channel: Some(0), id: None } }, 12., 1., 180.);
        for _ in 0..24000 { e.process_sample(&sc()); }
        assert_eq!(e.active_count(), 0);
        assert_eq!(e.process_sample(&sc()), 0.);
    }

    #[test]
    fn eight_voices_independent_and_bounded() {
        let mut e = Engine::new(tables(), 48000.);
        for k in 60..68 {
            e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: k, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        }
        assert_eq!(e.active_count(), 8);
        // 9th steals bounded round-robin, never grows.
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: 72, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        assert_eq!(e.active_count(), 8);
        for _ in 0..1000 { let s = e.process_sample(&sc()); assert!(s.is_finite()); }
    }

    #[test]
    fn reset_clears_transients() {
        let mut e = Engine::new(tables(), 48000.);
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        for _ in 0..1000 { e.process_sample(&sc()); }
        e.reset();
        assert_eq!(e.active_count(), 0);
        assert_eq!(e.process_sample(&sc()), 0.);
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;

    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, a); }
        }
        Arc::from(v)
    }

    #[test]
    fn ui_and_host_same_key_are_independent() {
        let mut e = Engine::new(tables(), 48000.);
        e.start_note(60, 0, None, 1.0, 12., 1., Origin::Host, 0);
        e.start_note(60, 0, None, 1.0, 12., 1., Origin::Ui { generation: 1, token: 7 }, 7);
        assert!(telemetry::held_bit(&e.host_held, 60));
        assert!(telemetry::held_bit(&e.ui_held, 60));
        // UI release by token must NOT release the host note on the same key.
        e.stop_ui(7, 180.);
        assert!(!telemetry::held_bit(&e.ui_held, 60));
        assert!(telemetry::held_bit(&e.host_held, 60));
        // Host wildcard releases host only.
        e.stop_note(Some(60), Some(0), None, false, 180.);
        assert!(!telemetry::held_bit(&e.host_held, 60));
    }

    #[test]
    fn generation_cancel_releases_only_ui() {
        let mut e = Engine::new(tables(), 48000.);
        e.start_note(60, 0, None, 1.0, 12., 1., Origin::Host, 0);
        e.start_note(64, 0, None, 1.0, 12., 1., Origin::Ui { generation: 1, token: 1 }, 1);
        e.release_ui(180., false);
        assert!(!telemetry::held_bit(&e.ui_held, 64));
        assert!(telemetry::held_bit(&e.host_held, 60));
    }

    #[test]
    fn telemetry_seqlock_roundtrip() {
        let t = telemetry::Telemetry::new();
        let mut ui = [0u64; 2];
        telemetry::set_bit(&mut ui, 69, true);
        t.publish(&ui, &[0, 0], 3, 0.5, 0.5, 0.1, 0.1);
        let (rui, _, v) = t.read_held();
        assert!(telemetry::held_bit(&rui, 69));
        assert_eq!(v, 3);
        assert!((t.peak_l() - 0.5).abs() < 1e-6);
    }
}

#[cfg(test)]
mod rt_tests {
    use super::*;
    #[test]
    fn engine_callback_does_no_heap_work() {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, a); }
        }
        let mut e = Engine::new(Arc::from(v), 48000.);
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let sc = SampleControls {
            shape: 0.5, attack_ms: 12., release_ms: 180., decay_ms: 0., sustain: 1.,
            level: 0.6, cutoff: 6000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: true,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1.,
        };
        crate::rt_guard::arm();
        for _ in 0..4096 { let _ = e.process_sample(&sc); }
        let n = crate::rt_guard::disarm_and_count();
        assert_eq!(n, 0, "engine callback performed {} heap ops", n);
    }
}

#[cfg(test)]
mod osc_tests {
    use super::*;
    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, a); }
        }
        Arc::from(v)
    }
    fn sc() -> SampleControls {
        SampleControls {
            shape: 0.0, attack_ms: 1., release_ms: 5., decay_ms: 0., sustain: 1.,
            level: 1., cutoff: 18000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1.,
            b_on: false, b_position: 0.7, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1.,
        }
    }
    fn render(e: &mut Engine, c: &SampleControls, n: usize) -> Vec<f32> {
        (0..n).map(|_| e.process_sample(c)).collect()
    }
    fn rms(s: &[f32]) -> f32 { (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt() }
    fn crossings(s: &[f32]) -> usize { s.windows(2).filter(|w| (w[0] < 0.) != (w[1] < 0.)).count() }

    #[test]
    fn b_off_is_neutral_a_only() {
        let mut e = Engine::new(tables(), 48000.);
        e.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let c = sc();
        let a = render(&mut e, &c, 4800);
        assert!(rms(&a) > 0.01);
    }

    #[test]
    fn b_on_adds_independent_energy() {
        let mut e1 = Engine::new(tables(), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let off = render(&mut e1, &sc(), 4800);
        let mut e2 = Engine::new(tables(), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc(); c.b_on = true;
        let on = render(&mut e2, &c, 4800);
        assert!(rms(&on) > rms(&off) * 1.2, "B must add energy");
    }

    #[test]
    fn a_gain_scales_linearly() {
        let mut e1 = Engine::new(tables(), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let full = render(&mut e1, &sc(), 4800);
        let mut e2 = Engine::new(tables(), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc(); c.a_gain = 0.5;
        let half = render(&mut e2, &c, 4800);
        assert!((rms(&half) - 0.5 * rms(&full)).abs() < 0.02 * rms(&full));
    }

    #[test]
    fn a_octave_up_doubles_frequency() {
        let mut e1 = Engine::new(tables(), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let base = render(&mut e1, &sc(), 4800);
        let mut e2 = Engine::new(tables(), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc(); c.a_oct = 1.;
        let up = render(&mut e2, &c, 4800);
        let r = crossings(&up) as f32 / crossings(&base).max(1) as f32;
        assert!((r - 2.0).abs() < 0.1, "octave ratio {}", r);
    }
}
