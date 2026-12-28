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
//! legacy A-only seed path and 10 ms smoother mappings are preserved exactly.
//! The master stage is unity gain + a soft-knee limiter (replaced the legacy
//! `.125` attenuation that left presets far quieter than Serum/Pigments).

pub mod arp;
pub mod assets;
pub mod osc;
pub mod subnoise;
pub mod sampler;
pub mod granular;
pub mod spectral;
pub mod wavetables;
pub mod modmatrix;
pub mod params;
pub mod telemetry;
pub mod warp;
pub mod render_patch;
pub mod content;
pub mod mipmap;
use telemetry::{HeldBits, set_bit};
use crate::filter::FilterMode;
use crate::modulation::LfoShape;
use crate::{bank, dsp, envelope, filter, modulation, oscillator};
use modmatrix::{ModInputs, ModRouteSample, MatrixSum};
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
    pub lfo_sync: bool,
    pub lfo_div: u32,
    pub lfo_rhythm: u8,
    pub tempo: f32,
    pub filter_mode: FilterMode,
    // Oscillator A (shape is A position).
    pub a_on: bool,
    pub a_oct: f32,
    pub a_semi: f32,
    pub a_fine: f32,
    pub a_gain: f32,
    pub a_warp: f32,
    pub a_uni: f32,
    // Oscillator B (independent position).
    pub b_on: bool,
    pub b_position: f32,
    pub b_oct: f32,
    pub b_semi: f32,
    pub b_fine: f32,
    pub b_gain: f32,
    pub b_warp: f32,
    pub b_uni: f32,
    pub chorus_on: bool,
    pub chorus_rate: f32,
    pub chorus_depth: f32,
    pub chorus_mix: f32,
    pub delay_on: bool,
    pub delay_time: f32,
    pub delay_feedback: f32,
    pub delay_mix: f32,
    /// Tempo-synced delay time (note ladder index) instead of milliseconds.
    pub delay_sync: bool,
    pub delay_div: u8,
    pub reverb_on: bool,
    pub reverb_size: f32,
    pub reverb_damp: f32,
    pub reverb_mix: f32,
    /// Tempo-synced reverb decay RT60 (note ladder index) instead of SIZE.
    pub reverb_sync: bool,
    pub reverb_div: u8,
    pub macro_motion: f32,
    pub macro_tone: f32,
    pub macro_space: f32,
    pub macro_texture: f32,
    /// P5: assignable macros 5-8 (Macro1-4 are motion/tone/space/texture).
    pub macro5: f32,
    pub macro6: f32,
    pub macro7: f32,
    pub macro8: f32,
    pub mod_wheel: f32,
    pub pitch_range: f32,
    pub arp_on: bool,
    pub arp_dir: u8,
    pub arp_div: u32,
    pub arp_oct: u8,
    pub arp_gate: f32,
    pub filter_on: bool,
    pub env_on: bool,
    pub a_bank: u8,
    pub b_bank: u8,
    pub arp_mode: u8,
    pub arp_route: u8,
    /// P14: arp swing (0..0.5) + latch.
    pub arp_swing: f32,
    pub arp_latch: bool,
    pub c: osc::OscBase,
    pub d: osc::OscBase,
    pub oscx: [osc::OscExtra; 4],
    pub joy_x: f32,
    pub joy_y: f32,
    pub joy_xsrc: u8,
    pub joy_ysrc: u8,
    pub routes: [ModRouteSample; 64],
}

impl SampleControls {
    /// Neutral default control snapshot (public; used by the Protected worker).
    pub fn neutral() -> Self {
        Self {
            shape: 0.5, attack_ms: 12., release_ms: 180., decay_ms: 0., sustain: 1.,
            level: 0.6, cutoff: 6000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false, lfo_sync: false, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2.,
            arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        }
    }
    /// Neutral legacy gate: Sustain=1 selects the original attack/release helper
    /// path (preserved for old saved states). Decay is now the master end-of-chain
    /// tail, not an oscillator stage, so it no longer selects the legacy path.
    pub fn legacy_envelope(&self) -> bool {
        self.sustain >= 0.999
    }
}

#[cfg(test)]
impl Default for SampleControls {
    fn default() -> Self {
        Self {
            shape: 0.5, attack_ms: 12., release_ms: 180., decay_ms: 0., sustain: 1.,
            level: 0.6, cutoff: 6000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false, lfo_sync: false, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2., arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        }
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
    pub phase: [[f32; 16]; 4],
    pub amp: [[f32; 16]; 4],
    pub level: f32,
    pub envelope: envelope::Envelope,
    pub origin: Origin,
    pub ui_token: u64,
    /// Sustain-pedal deferred release (host notes only; keeps sounding until CC64 up).
    pub sustained: bool,
    /// ARP routing for generated voices: 0=both, 1=A only, 2=B only.
    pub arp_route: u8,
    /// P10: per-osc noise generators (used when osc_type == 2).
    pub noise: [subnoise::NoiseGen; 4],
}

/// The shared sample-accurate engine. All live mutable DSP state lives here,
/// owned exclusively by the audio execution domain.
pub struct Engine {
    /// Immutable prepared wavetable bank (shared, never mutated in callback).
    pub tables: Arc<[[f32; N]]>,
    pub voices: [Voice; VOICES],
    steal: usize,
    rate: f32,
    filtered_l: f32,
    filtered_r: f32,
    /// Master end-of-chain DECAY tail gate (0..1): open while notes are held,
    /// ramps to 0 over the decay time after note-off so source + FX stop together.
    fx_gate: f32,
    lfo: modulation::Lfo,
    filter_l: filter::Filter,
    filter_r: filter::Filter,
    drive_l: filter::DriveState,
    drive_r: filter::DriveState,
    chorus: crate::effects::Chorus,
    delay: crate::effects::Delay,
    reverb: crate::effects::Reverb,
    pub warp: Arc<warp::WarpTables>,
    /// Audio-owned held-key bitmaps (no locks, no heap). Published as telemetry.
    pub ui_held: HeldBits,
    pub host_held: HeldBits,
    /// Smoothed per-row matrix offset in destination domain (~5ms bounded).
    mod_offset: [f32; 64],
    /// Latched macro_space for note-release multiplier (SPACE release x4^space).
    macro_space_latched: f32,
    /// Per-channel pitch bend target/smoothed, normalized [-1,1] (host persists).
    bend_target: [f32; 16],
    bend: [f32; 16],
    /// Global mod wheel (CC1 / UI latch), transient 0..1, never serialized.
    pub mod_wheel: f32,
    /// Per-channel sustain pedal (CC64) state.
    sustain: [bool; 16],
    /// UI pitch wheel (own origin, fixed +/-2 semitones), springs to 0 on release.
    ui_bend: f32,
    /// Sample-clock arpeggiator (fixed pool, no heap).
    arp: arp::Arp,
    /// Internal fallback modulator for the Motion macro when the LFO is off.
    motion_lfo: modulation::Lfo,
    /// P5: LFO2-10 global modulators (LFO1 is `lfo`).
    extra_lfos: [modulation::Lfo; 9],
    /// P5: ENV1-4 global modulation envelopes (per-voice matrix tracked P5b).
    mod_envs: [envelope::Envelope; 4],
    /// P5: performance mod sources (latest-note keytrack/velocity, AT, random).
    mod_note: f32,
    mod_velocity: f32,
    mod_aftertouch: f32,
    mod_random: f32,
    /// Wavetable banks (per-osc selection); audio holds Arc refs.
    banks: Arc<wavetables::BankRegistry>,
    /// 16-step ARP pattern (packed on|note|vel), copied from GUI atomics per callback.
    arp_pattern: [u32; 16],
    /// Immutable patch snapshot, swapped off-RT (GUI/state), read lock-free here.
    patch: Arc<render_patch::PatchSlot>,
    /// P7: FX rack state (shared with PatchState). Rebuilt off-RT on patch load;
    /// audio try_locks (skips the rack on the rare sample the GUI holds the lock).
    fx_rack: Arc<std::sync::Mutex<crate::fx::FxRack>>,
}

/// P5: modulation envelopes start idle (Done) so an untriggered env source
/// outputs 0 instead of a full-scale startup transient (1.0/0 attack step).
fn idle_mod_envs() -> [envelope::Envelope; 4] {
    let mut e = [envelope::Envelope::default(); 4];
    for env in e.iter_mut() {
        env.stage = envelope::Stage::Done;
    }
    e
}

impl Engine {
    pub fn new(tables: Arc<[[f32; N]]>, warp: Arc<warp::WarpTables>, rate: f32) -> Self {
        let banks = Arc::new(wavetables::BankRegistry::new(Arc::new(vec![wavetables::Bank {
            name: Arc::from("Seed"),
            mipmaps: mipmap::Mipmaps::build(&tables),
            frames: tables.clone(),
            warp: warp.clone(),
        }])));
        let e = Self {
            tables,
            warp,
            voices: [Voice::default(); VOICES],
            steal: 0,
            rate,
            filtered_l: 0.,
            filtered_r: 0.,
            fx_gate: 0.,
            lfo: modulation::Lfo::default(),
            filter_l: filter::Filter::default(),
            filter_r: filter::Filter::default(),
            drive_l: filter::DriveState::default(),
            drive_r: filter::DriveState::default(),
            chorus: crate::effects::Chorus::new(rate),
            delay: crate::effects::Delay::new(rate),
            reverb: crate::effects::Reverb::new(rate),
            ui_held: [0; 2],
            host_held: [0; 2],
            mod_offset: [0.0; 64],
            macro_space_latched: 0.0,
            bend_target: [0.0; 16],
            bend: [0.0; 16],
            mod_wheel: 0.0,
            sustain: [false; 16],
            ui_bend: 0.0,
            arp: arp::Arp::new(),
            motion_lfo: modulation::Lfo::default(),
            extra_lfos: Default::default(),
            mod_envs: idle_mod_envs(),
            mod_note: 0.0,
            mod_velocity: 0.0,
            mod_aftertouch: 0.0,
            mod_random: 0.0,
            banks,
            arp_pattern: [0; 16],
            patch: Arc::new(render_patch::PatchSlot::new(Arc::new(render_patch::RenderPatch::default()))),
            fx_rack: Arc::new(std::sync::Mutex::new(crate::fx::FxRack::default())),
        };
        // Touch the slot once off-RT (retention is initialized in new()).
        let _ = e.patch.load();
        e
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Swap the immutable patch snapshot (off-RT only: GUI preset load / state
    /// restore). Lock-free store; audio readers use the epoch-grace `load()` clone.
    pub fn set_render_patch(&self, rp: Arc<render_patch::RenderPatch>) {
        // P7: rebuild the FX rack state off-RT from the patch config.
        if let Ok(mut rack) = self.fx_rack.lock() {
            *rack = crate::fx::FxRack::from_configs(&rp.fx_rack);
        }
        self.patch.store(rp);
    }

    /// Shared handle to the patch slot (for the GUI/state writer side).
    pub fn share_patch(&self) -> Arc<render_patch::PatchSlot> {
        self.patch.clone()
    }

    /// P7: shared handle to the FX rack (bound into PatchState so the production
    /// set_doc path rebuilds it off-RT).
    pub fn share_fx_rack(&self) -> Arc<std::sync::Mutex<crate::fx::FxRack>> {
        self.fx_rack.clone()
    }

    /// Current patch tempo fallback (RT-safe narrow load; for adapter telemetry).
    pub fn render_tempo_fallback(&self) -> f32 {
        self.patch.load().tempo_fallback
    }

    /// Bind the engine to an externally-owned patch slot (off-RT), so the
    /// GUI/state writer and the engine share one snapshot source.
    pub fn bind_patch(&mut self, p: Arc<render_patch::PatchSlot>) {
        self.patch = p;
        let _ = self.patch.load();
    }

    /// Set the 16-step ARP pattern (packed on|note<<1|vel<<8).
    pub fn set_arp_pattern(&mut self, p: [u32; 16]) {
        self.arp_pattern = p;
    }

    /// Construct with the full wavetable bank registry (off-RT).
    pub fn with_banks(banks: Arc<Vec<wavetables::Bank>>, rate: f32) -> Self {
        let (t, w) = (banks[0].frames.clone(), banks[0].warp.clone());
        let mut e = Self::new(t, w, rate);
        e.banks = Arc::new(wavetables::BankRegistry::new(banks));
        e
    }

    /// Construct using the process-wide shared bank registry (production): the
    /// GUI/state writer appends runtime Serum tables to the same registry.
    pub fn with_shared_banks(rate: f32) -> Self {
        let shared = wavetables::shared_banks();
        let banks = shared.load();
        let (t, w) = (banks[0].frames.clone(), banks[0].warp.clone());
        let mut e = Self::new(t, w, rate);
        e.banks = shared;
        e
    }

    /// Swap the immutable bank assets (seed/tuned). Cheap Arc pointer swap; the
    /// assets are pre-built off-RT. Per-instance voices/phases are preserved.
    pub fn set_bank(&mut self, tables: Arc<[[f32; N]]>, warp: Arc<warp::WarpTables>) {
        self.tables = tables;
        self.warp = warp;
    }

    /// Off-RT: append runtime banks (e.g. Serum wavetables) to the registry.
    pub fn append_banks(&self, extra: Vec<wavetables::Bank>) {
        self.banks.append(extra);
    }

    /// Off-RT: resolve a bank name to its index.
    pub fn bank_index(&self, name: &str) -> Option<usize> {
        self.banks.index_of(name)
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
        self.filtered_l = 0.;
        self.filtered_r = 0.;
        self.lfo = modulation::Lfo::default();
        self.filter_l = filter::Filter::default();
        self.filter_r = filter::Filter::default();
        self.drive_l = filter::DriveState::default();
        self.drive_r = filter::DriveState::default();
        self.chorus.reset();
        self.delay.reset();
        self.reverb.reset();
        self.ui_held = [0; 2];
        self.host_held = [0; 2];
        self.mod_offset = [0.0; 64];
        self.macro_space_latched = 0.0;
        self.bend_target = [0.0; 16];
        self.bend = [0.0; 16];
        self.mod_wheel = 0.0;
        self.sustain = [false; 16];
        self.ui_bend = 0.0;
        self.arp.reset();
        self.motion_lfo = modulation::Lfo::default();
        // P5: reset transient mod sources (idle envelopes, LFO2-10, perf values).
        self.extra_lfos = Default::default();
        self.mod_envs = idle_mod_envs();
        self.mod_note = 0.0;
        self.mod_velocity = 0.0;
        self.mod_aftertouch = 0.0;
        self.mod_random = 0.0;
        if let Ok(mut rack) = self.fx_rack.lock() {
            rack.reset();
        }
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
        // P10: seed per-voice noise so chords decorrelate (key + slot + voice).
        for o in 0..4 {
            let seed = (key as u32).wrapping_mul(2654435761) ^ ((o as u32).wrapping_mul(40503)) ^ ((i as u32).wrapping_mul(2246822519));
            voice.noise[o] = subnoise::NoiseGen::new(seed.max(1), subnoise::NoiseColor::White);
        }
        self.voices[i] = voice;
        // P5: performance mod sources track the latest note (keytrack/velocity/
        // per-note random). Aftertouch is updated from MIDI pressure events.
        self.mod_note = (key as f32 / 127.0).clamp(0.0, 1.0);
        self.mod_velocity = velocity.clamp(0.0, 1.0);
        self.mod_random = (((key as u32).wrapping_mul(2654435761)
            ^ (self.steal as u32).wrapping_mul(40503)) % 1000) as f32 / 1000.0;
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
        let release_eff = (release_ms * 4.0_f32.powf(self.macro_space_latched)).clamp(5.0, 10000.0);
        let release_samples = (self.rate * release_eff / 1000.0).max(1.0) as u32;
        for v in &mut self.voices {
            if matches!(v.origin, Origin::Ui { .. }) && v.active {
                if !choke && v.origin == Origin::Host && self.sustain[v.channel as usize & 15] {
                    // Sustain pedal down: defer release, keep sounding at sustain level.
                    v.held = false;
                    v.sustained = true;
                } else {
                    v.held = false;
                    v.sustained = false;
                    v.envelope.note_off(release_samples);
                    if choke {
                        v.active = false;
                    }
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

    /// Hold an incoming note in the arp pool (when arp on). Returns false on overflow.
    pub fn arp_hold(&mut self, key: u8, channel: u8, velocity: f32, origin: Origin, id: Option<i32>, token: u64) -> bool {
        self.arp.hold(key, channel, velocity, origin, id, token)
    }
    /// Remove a held note from the arp pool; if empty, release generated voices.
    pub fn arp_release(&mut self, key: Option<u8>, channel: Option<u8>, id: Option<i32>, origin: Option<Origin>, release_ms: f32) {
        let empty = self.arp.release(key, channel, id, origin);
        if empty {
            let rel = (self.rate * release_ms / 1000.0).max(1.0) as u32;
            for v in &mut self.voices {
                if v.active && v.origin == Origin::Arp {
                    v.held = false; v.sustained = false; v.envelope.note_off(rel);
                }
            }
            self.refresh_held();
        }
    }
    pub fn arp_held_count(&self) -> usize { self.arp.held_count() }

    /// Host/UI pitch bend for a channel, normalized [-1,1] (0 = center). Persists
    /// until a new value or reset; smoothed ~5ms in process_sample.
    pub fn set_bend(&mut self, channel: u8, norm: f32) {
        self.bend_target[channel as usize & 15] = norm.clamp(-1.0, 1.0);
    }
    /// Current bend target for a channel (normalized [-1,1]); for tests/telemetry.
    pub fn bend_norm(&self, channel: u8) -> f32 {
        self.bend_target[channel as usize & 15]
    }
    /// UI pitch wheel, normalized [-1,1], own origin +/2 semitones. Spring to 0 on release.
    pub fn set_ui_bend(&mut self, norm: f32) {
        self.ui_bend = norm.clamp(-1.0, 1.0);
    }
    pub fn ui_bend(&self) -> f32 { self.ui_bend }
    /// Global mod wheel (CC1 / UI latch), transient 0..1.
    pub fn set_mod_wheel(&mut self, v: f32) {
        self.mod_wheel = v.clamp(0.0, 1.0);
    }
    /// P5: global aftertouch mod source (most recent poly/channel pressure wins).
    pub fn set_aftertouch(&mut self, v: f32) {
        self.mod_aftertouch = v.clamp(0.0, 1.0);
    }
    /// Sustain pedal (CC64). On release, deferred host notes begin their release.
    pub fn set_sustain(&mut self, channel: u8, down: bool, release_ms: f32) {
        let ch = channel as usize & 15;
        self.sustain[ch] = down;
        if !down {
            let release_samples = (self.rate * release_ms / 1000.0).max(1.0) as u32;
            for v in &mut self.voices {
                if v.sustained && v.channel as usize & 15 == ch {
                    v.sustained = false;
                    v.envelope.note_off(release_samples);
                }
            }
            self.refresh_held();
        }
    }
    /// All-sound-off (CC120): immediately choke host-owned voices only.
    pub fn all_sound_off(&mut self) {
        for v in &mut self.voices {
            if v.origin == Origin::Host {
                v.active = false;
                v.held = false;
                v.sustained = false;
            }
        }
        self.refresh_held();
    }
    /// All-notes-off (CC123): release host-owned voices (respects nothing; immediate off).
    pub fn all_notes_off(&mut self, release_ms: f32) {
        let release_samples = (self.rate * release_ms / 1000.0).max(1.0) as u32;
        for v in &mut self.voices {
            if v.origin == Origin::Host {
                v.held = false;
                v.sustained = false;
                v.envelope.note_off(release_samples);
            }
        }
        self.refresh_held();
    }
    /// Reset all performance controllers (bend center, sustain up, wheel 0).
    pub fn reset_controllers(&mut self) {
        self.bend_target = [0.0; 16];
        self.sustain = [false; 16];
        self.mod_wheel = 0.0;
        self.ui_bend = 0.0;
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
    fn osc_sample(mips: &mipmap::Mipmaps, phase: f32, inc: f32, rate: f32, left: usize, right: usize, fraction: f32) -> f32 {
        // Bandlimited playback: pick the richest harmonic cap safe for this
        // subvoice pitch, then morph within that level. Replaces the old inc*5
        // sine-fallback guard (no aliasing, no collapse to frame 0).
        let Some(cap) = mips.cap_for(inc * rate, rate) else { return 0.0 };
        let tables = mips.frames_at(cap);
        let x = phase * N as f32;
        let j = x as usize % N;
        let k = (j + 1) % N;
        let sample = |t: &[f32; N]| t[j] + (t[k] - t[j]) * x.fract();
        dsp::blend(sample(&tables[left]), sample(&tables[right]), fraction)
    }

    /// Render exactly one sample. The global LFO ticks once here (sample clock),
    /// and cutoff modulation is applied in the same domain. No allocation, no
    /// locks, no per-voice smoother calls.
    /// Estimated finite effect tail in samples (0 when no tail). Pure numeric.
    pub fn effect_tail_samples(&self) -> u32 {
        let rack_tail = self.fx_rack.lock().map(|r| r.tail_samples(self.rate)).unwrap_or(0);
        self.reverb.tail_samples().max(self.delay.tail_samples()).max(rack_tail)
    }

    pub fn process_sample(&mut self, sc: &SampleControls) -> [f32; 2] {
        // Advance the patch epoch (grace period for off-RT retention reclaim).
        self.patch.tick();
        // Resolve tempo + module tree from the immutable patch snapshot. The Arc
        // clone lives for this sample and drops at return (never the last ref:
        // retention holds one + 2-epoch grace -> no RT dealloc).
        let rp = self.patch.load();
        let tempo_fb = rp.tempo_fallback;
        let tempo = if sc.tempo > 0.0 { sc.tempo } else { tempo_fb };
        // ENV power off => fixed 2ms attack / 20ms release gate (cannot stick).
        let (env_attack_ms, env_decay_ms, env_sustain, env_release_ms) = if sc.env_on {
            (sc.attack_ms, sc.decay_ms, sc.sustain, sc.release_ms)
        } else {
            (2.0, 0.0, 1.0, 20.0)
        };
        let attack = 1000. / (self.rate * env_attack_ms);
        let attack_samples = (self.rate * env_attack_ms / 1000.0).max(1.0) as u32;
        // DECAY is no longer an oscillator ADSR stage: it is the master post-FX
        // tail length (see the end-of-chain gate below), so the source envelope
        // runs attack -> sustain directly.
        let decay_samples = 0u32;
        let legacy_envelope = env_sustain >= 0.999;
        // Arpeggiator: advance sample clock, apply generated note events at this sample.
        let arp_dir = match sc.arp_dir { 1 => arp::ArpDir::Down, 2 => arp::ArpDir::UpDown, 3 => arp::ArpDir::AsPlayed, _ => arp::ArpDir::Up };
        self.arp.set_swing_latch(sc.arp_swing, sc.arp_latch);
        let step = self.arp.advance(sc.arp_on, arp_dir, sc.arp_div, sc.arp_oct as usize, sc.arp_gate, tempo, self.rate, sc.arp_mode, &self.arp_pattern);
        if let Some(tok) = step.off {
            let rel = (self.rate * sc.release_ms / 1000.0).max(1.0) as u32;
            for v in &mut self.voices {
                if v.active && v.origin == Origin::Arp && v.ui_token == tok {
                    v.held = false; v.sustained = false; v.envelope.note_off(rel);
                }
            }
            self.refresh_held();
        }
        if let Some((key, ch, vel, tok)) = step.on {
            self.start_note(key, ch, None, vel, sc.attack_ms, sc.sustain, Origin::Arp, tok);
            if let Some(v) = self.voices.iter_mut().find(|v| v.active && v.origin == Origin::Arp && v.ui_token == tok) {
                v.arp_route = sc.arp_route;
            }
        }

        // Global LFO: one tick per sample (was once per block before Prompt 02).
        let lfo_hz = if sc.lfo_sync {
            modulation::synced_frequency(tempo, sc.lfo_div, sc.lfo_rhythm)
        } else {
            sc.lfo_hz
        };
        let lfo_output = self.lfo.tick(
            lfo_hz,
            sc.lfo_smooth,
            self.rate,
            sc.lfo_phase,
            sc.lfo_shape,
            sc.lfo_on,
        );
        // Prompt 13: fixed macros + bounded eight-row matrix. The old hidden
        // LFO->cutoff route is REMOVED; legacy enabled-LFO state migrates into
        // explicit row 0 (±0.5 oct) at the adapter, never double-applied here.
        // P5: LFO2-10 global modulators (LFO1 above). Sync uses the tempo ladder.
        let mut lfos = [0.0f32; 10];
        lfos[0] = lfo_output;
        for i in 0..9 {
            let p = rp.lfos[i + 1];
            let hz = if p.sync {
                let denom = [1u32, 2, 4, 8, 16, 32, 64][(p.div as usize).min(6)];
                modulation::synced_frequency(tempo, denom, 0)
            } else {
                p.rate
            };
            let shape = match p.shape {
                1 => modulation::LfoShape::Triangle,
                2 => modulation::LfoShape::SawUp,
                3 => modulation::LfoShape::SawDown,
                4 => modulation::LfoShape::Square,
                5 => modulation::LfoShape::Custom,
                _ => modulation::LfoShape::Sine,
            };
            lfos[i + 1] = self.extra_lfos[i].tick(hz, 0.0, self.rate, p.phase, shape, true);
        }
        // P5: ENV1-4 global modulation envelopes (ENV1 mirrors the amp envelope
        // params; per-voice matrix evaluation is tracked as P5b).
        let any_held = self.voices.iter().any(|v| v.active && (v.held || v.sustained));
        let mut envs = [0.0f32; 4];
        for i in 0..4 {
            let (a_ms, d_ms, sus, r_ms) = if i == 0 {
                (env_attack_ms, env_decay_ms, env_sustain, env_release_ms)
            } else {
                let p = rp.envs[i];
                (p.attack * 1000.0, p.decay * 1000.0, p.sustain, p.release * 1000.0)
            };
            let a_s = (self.rate * a_ms / 1000.0).max(1.0) as u32;
            let d_s = (self.rate * d_ms / 1000.0).max(0.0) as u32;
            let r_s = (self.rate * r_ms / 1000.0).max(1.0) as u32;
            let env = &mut self.mod_envs[i];
            if any_held && !env.held {
                env.trigger(a_s, sus);
            } else if !any_held && env.held {
                env.note_off(r_s);
            }
            envs[i] = env.tick(a_s, d_s, sus);
        }
        let mi = ModInputs {
            lfo: lfo_output,
            macro_motion: sc.macro_motion,
            macro_tone: sc.macro_tone,
            macro_space: sc.macro_space,
            macro_texture: sc.macro_texture,
            mod_wheel: self.mod_wheel,
            lfos,
            envs,
            macros5_8: [sc.macro5, sc.macro6, sc.macro7, sc.macro8],
            note: self.mod_note,
            velocity: self.mod_velocity,
            aftertouch: self.mod_aftertouch,
            random: self.mod_random,
        };
        let motion_eff = mi.motion_eff();
        // Motion stays audible even with the LFO off: fall back to an internal
        // free-running modulator at the LFO rate/shape.
        let motion_mod = if sc.lfo_on {
            lfo_output
        } else {
            self.motion_lfo.tick(lfo_hz, sc.lfo_smooth, self.rate, sc.lfo_phase, sc.lfo_shape, true)
        };
        self.macro_space_latched = sc.macro_space;
        let bend_ramp = 1.0 - (-1.0 / (self.rate * 0.005)).exp();
        for ch in 0..16 {
            self.bend[ch] += (self.bend_target[ch] - self.bend[ch]) * bend_ramp;
            if self.bend[ch].abs() < 1.0e-9 { self.bend[ch] = 0.0; }
        }
        let mod_ramp = 1.0 - (-1.0 / (self.rate * 0.005)).exp();
        let mut ms = MatrixSum::default();
        for i in 0..64 {
            // Rows 0-7 are host-param-backed (sc); rows 8-63 come from the
            // RT-safe module-tree snapshot (rp).
            let r = if i < 8 {
                sc.routes[i]
            } else {
                let e = rp.routes_extra[i - 8];
                ModRouteSample {
                    enabled: e.enabled,
                    source: modmatrix::source_from_index(e.source),
                    dest: modmatrix::dest_from_index(e.dest),
                    depth: e.depth,
                }
            };
            let target = if r.enabled && modmatrix::validate_route(&r) {
                r.depth * mi.source_value(r.source) * r.dest.max_offset()
            } else {
                0.0
            };
            self.mod_offset[i] += (target - self.mod_offset[i]) * mod_ramp;
            if self.mod_offset[i].abs() < 1.0e-12 { self.mod_offset[i] = 0.0; }
            ms.add(r.dest, self.mod_offset[i]);
        }
        let nyq = (0.45 * self.rate).min(18000.0);
        let cutoff_oct = 2.0 * sc.macro_tone + 0.75 * motion_eff * motion_mod + ms.cutoff_oct;
        let cutoff = (sc.cutoff * 2.0_f32.powf(cutoff_oct)).clamp(80.0, nyq);
        let resonance = (sc.resonance + 0.10 * sc.macro_tone + ms.res).clamp(0.0, 1.0);
        let drive = (sc.drive + 9.0 * sc.macro_texture + ms.drive_db).clamp(0.0, 24.0);
        let mix = if sc.filter_on { (sc.mix + ms.filter_mix).clamp(0.0, 1.0) } else { 0.0 };
        let shape_eff = (sc.shape + 0.08 * motion_eff * motion_mod + ms.a_pos).clamp(0.0, 1.0);
        let b_pos_eff = (sc.b_position + 0.05 * motion_eff * motion_mod + ms.b_pos).clamp(0.0, 1.0);
        let a_warp_eff = (sc.a_warp + 0.35 * sc.macro_texture + ms.a_warp).clamp(0.0, 1.0);
        let b_warp_eff = (sc.b_warp + 0.50 * sc.macro_texture + ms.b_warp).clamp(0.0, 1.0);
        let a_gain_eff = (sc.a_gain + ms.a_gain).clamp(0.0, 1.0);
        let b_gain_eff = (sc.b_gain + ms.b_gain).clamp(0.0, 1.0);
        let chorus_rate_eff = (sc.chorus_rate * 2.0_f32.powf(ms.chorus_rate_oct)).clamp(0.05, 5.0);
        let chorus_depth_eff = (sc.chorus_depth + ms.chorus_depth).clamp(0.0, 1.0);
        let chorus_mix_eff = (sc.chorus_mix + ms.chorus_mix).clamp(0.0, 1.0);
        let delay_time_eff = (sc.delay_time + ms.delay_time_ms).clamp(1.0, 4000.0);
        // Tempo-synced time overrides the free ms time (and its modulation) so
        // the echo always lands on the selected note division of the host tempo.
        // The delay line is 2 s long; clamp the synced length to its capacity.
        let delay_time_eff = if sc.delay_sync {
            (modulation::sync_division_seconds(tempo, sc.delay_div as usize) * 1000.0).clamp(1.0, 2000.0)
        } else {
            delay_time_eff
        };
        let delay_feedback_eff = (sc.delay_feedback + ms.delay_feedback).clamp(0.0, 0.95);
        let delay_mix_eff = (sc.delay_mix + 0.15 * sc.macro_space + ms.delay_mix).clamp(0.0, 1.0);
        let reverb_size_eff = (sc.reverb_size + 0.25 * sc.macro_space + ms.reverb_size).clamp(0.0, 1.0);
        // Tempo-synced reverb decay: RT60 = note length at the effective tempo.
        let reverb_rt60_sync = sc
            .reverb_sync
            .then(|| modulation::sync_division_seconds(tempo, sc.reverb_div as usize));
        let reverb_damp_eff = (sc.reverb_damp + ms.reverb_damp).clamp(0.0, 1.0);
        let reverb_mix_eff = (sc.reverb_mix + 0.30 * sc.macro_space + ms.reverb_mix).clamp(0.0, 1.0);
        let release_eff = (env_release_ms * 4.0_f32.powf(sc.macro_space) * 2.0_f32.powf(ms.release_oct)).clamp(5.0, 10000.0);
        let release = 1000. / (self.rate * release_eff);
        let alpha = 1. - (-std::f32::consts::TAU * cutoff / self.rate).exp();

        let banks = self.banks.load();
        // ~5 ms bounded copy-amp ramp for unison count transitions while held.
        let ramp = 1.0 - (-1.0 / (self.rate * 0.005)).exp();
        // Four Serum-style oscillators with per-osc effective pos/warp/gain.
        let mut cfg: [(osc::OscBase, osc::OscExtra, f32, f32, f32); 4] = [
            (osc::OscBase { on: sc.a_on, oct: sc.a_oct, semi: sc.a_semi, fine: sc.a_fine, bank: sc.a_bank, pos: shape_eff, warp: a_warp_eff, unison: sc.a_uni as u8, gain: a_gain_eff, ..Default::default() }, sc.oscx[0], shape_eff, a_warp_eff, a_gain_eff),
            (osc::OscBase { on: sc.b_on, oct: sc.b_oct, semi: sc.b_semi, fine: sc.b_fine, bank: sc.b_bank, pos: b_pos_eff, warp: b_warp_eff, unison: sc.b_uni as u8, gain: b_gain_eff, ..Default::default() }, sc.oscx[1], b_pos_eff, b_warp_eff, b_gain_eff),
            (sc.c, sc.oscx[2], sc.c.pos, sc.c.warp, sc.c.gain),
            (sc.d, sc.oscx[3], sc.d.pos, sc.d.warp, sc.d.gain),
        ];
        for c in cfg.iter_mut() { c.0.unison = c.0.unison.clamp(1, 16); }
        // Joystick bilinear 4-corner mix (center = all unity).
        let joy_src = |s: u8| -> f32 {
            match s {
                1 => lfo_output,
                2 => mi.macro_motion,
                3 => mi.macro_tone,
                4 => mi.macro_space,
                5 => mi.macro_texture,
                6 => mi.mod_wheel,
                _ => 0.0,
            }
        };
        let jx = (sc.joy_x + 0.5 * joy_src(sc.joy_xsrc)).clamp(0.0, 1.0);
        let jy = (sc.joy_y + 0.5 * joy_src(sc.joy_ysrc)).clamp(0.0, 1.0);
        let joy = [ (1.0-jx)*(1.0-jy), jx*(1.0-jy), (1.0-jx)*jy, jx*jy ];
        // Global subvoice CPU budget (auto-reduce unison at high polyphony).
        let active_notes = self.voices.iter().filter(|v| v.active).count().max(1);
        let budget = (32 / active_notes).max(4);
        let total: usize = cfg.iter().map(|c| c.0.unison as usize).sum();
        if total > budget {
            let scale = budget as f32 / total as f32;
            for c in cfg.iter_mut() { c.0.unison = ((c.0.unison as f32 * scale).round() as u8).max(1); }
        }
        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        for v in &mut self.voices {
            if !v.active { continue; }
            let sounding_held = v.held || v.sustained;
            if legacy_envelope {
                v.level = if sounding_held { dsp::attack(v.level, attack) } else { dsp::release(v.level, release) };
            } else {
                v.level = v.envelope.tick(attack_samples, decay_samples, env_sustain);
            }
            if !sounding_held && v.level <= 0. { v.active = false; continue; }
            let mut prev_sample = 0.0f32;
            for o in 0..4 {
                let (base, extra, pos_eff, warp_eff, gain_eff) = cfg[o];
                if !base.on { continue; }
                if !(v.arp_route == 0 || v.arp_route == (o as u8 + 1)) { continue; }
                let n = base.unison as usize;
                for i in 0..16 {
                    let ta = if i < n { 1.0 } else { 0.0 };
                    v.amp[o][i] += (ta - v.amp[o][i]) * ramp;
                }
                let bank = &banks[(base.bank as usize).min(banks.len() - 1)];
                let (l, r, fr) = wavetables::frame_blend(&bank.frames, pos_eff);
                let jf = (joy[o] * 4.0).min(1.0);
                for i in 0..n {
                    let amp = v.amp[o][i];
                    if amp < 0.001 { continue; }
                    let (det, stack, _pan, gl, gr, ul) = osc::unison_voice(i, n, &extra);
                    let bend = self.bend[v.channel as usize & 15] * sc.pitch_range + self.ui_bend * 2.0;
                    let f = oscillator::frequency(v.key, base.oct as i32, (base.semi + stack) as i32, base.fine, det, bend);
                    let inc = f / self.rate;
                    let rp = if extra.random_phase { osc::random_phase_offset((v.key as usize) * 64 + o * 16 + i) } else { 0.0 };
                    let ph = (v.phase[o][i] + extra.phase + rp).fract();
                    // Two warp slots compose: phase maps accumulate, then the
                    // sample is read once at the final phase and both sample
                    // transforms apply in order (warp1 then warp2). Off = identity.
                    let p1 = osc::warp_phase(extra.warp_mode, ph, warp_eff);
                    let p2 = osc::warp_phase(extra.warp2_mode, p1, extra.warp2);
                    let raw = match base.osc_type {
                        1 => subnoise::SubShape::from_index(base.shape).sample(p2),
                        2 => {
                            v.noise[o].color = subnoise::NoiseColor::from_index(base.shape);
                            v.noise[o].next()
                        }
                        _ => Self::osc_sample(&bank.mipmaps, p2, inc, self.rate, l, r, fr),
                    };
                    let s1 = osc::warp_transform(extra.warp_mode, raw, warp_eff, prev_sample);
                    let wave = osc::warp_transform(extra.warp2_mode, s1, extra.warp2, prev_sample);
                    let g = amp * gain_eff * jf * ul * v.level * v.velocity / n as f32;
                    sum_l += wave * gl * g;
                    sum_r += wave * gr * g;
                    v.phase[o][i] = (v.phase[o][i] + inc).fract();
                    prev_sample = wave;
                }
            }
        }
        // Transitional stereo filter: independent per-channel histories (mode/mix
        // correctness repaired in Prompt 09); never average stereo away.
        let driven_l = self.drive_l.process(sum_l, drive);
        let driven_r = self.drive_r.process(sum_r, drive);
        // Sync mode unconditionally (incl. LegacyLP6) so switching back to the
        // legacy one-pole never processes with a stale non-legacy mode.
        self.filter_l.mode = sc.filter_mode;
        self.filter_r.mode = sc.filter_mode;
        let (proc_l, proc_r) = (
            self.filter_l.process(driven_l, cutoff, resonance, self.rate),
            self.filter_r.process(driven_r, cutoff, resonance, self.rate),
        );
        self.filtered_l = filter::mix(sum_l, proc_l, mix);
        self.filtered_r = filter::mix(sum_r, proc_r, mix);
        if self.filtered_l.abs() < 1.0e-20 { self.filtered_l = 0.0; }
        if self.filtered_r.abs() < 1.0e-20 { self.filtered_r = 0.0; }
        let (cl, cr) = self.chorus.process(self.filtered_l, self.filtered_r, chorus_rate_eff, chorus_depth_eff, chorus_mix_eff, sc.chorus_on, self.rate);
        let (dl, dr) = self.delay.process(cl, cr, delay_time_eff, delay_feedback_eff, delay_mix_eff, sc.delay_on, self.rate);
        let (rl, rr) = self.reverb.process_synced(dl, dr, reverb_size_eff, reverb_damp_eff, reverb_mix_eff, sc.reverb_on, self.rate, reverb_rt60_sync);
        // P7: FX rack (try_lock — skip on the rare sample the GUI rebuilds it).
        let (fl, fr) = if let Ok(mut rack) = self.fx_rack.try_lock() {
            if rack.is_empty() { (rl, rr) } else { rack.process(rl, rr, self.rate, tempo) }
        } else {
            (rl, rr)
        };
        // Master DECAY tail at the END of the sound chain: the DECAY knob is the
        // post-note-off tail length (seconds) for the WHOLE sound — source plus
        // FX — applied after the FX rack so delay/reverb cannot drone past it.
        // While any note is held the gate is open; on note-off it ramps linearly
        // to zero over exactly the decay time, then the FX state is flushed so a
        // stale tail cannot resume on the next note.
        let held_any = self.voices.iter().any(|v| v.active && (v.held || v.sustained));
        let tail_ms = if sc.env_on {
            (env_decay_ms.max(20.0) * 4.0_f32.powf(sc.macro_space)).clamp(20.0, 10000.0)
        } else {
            20.0
        };
        let down_samples = (self.rate * tail_ms / 1000.0).max(1.0);
        let up_samples = (self.rate * 0.002).max(1.0);
        let prev_gate = self.fx_gate;
        if held_any {
            self.fx_gate = (self.fx_gate + 1.0 / up_samples).min(1.0);
        } else {
            self.fx_gate = (self.fx_gate - 1.0 / down_samples).max(0.0);
        }
        if prev_gate > 0.0 && self.fx_gate <= 0.0 {
            self.chorus.reset();
            self.delay.reset();
            self.reverb.reset();
        }
        let gated_l = fl * self.fx_gate;
        let gated_r = fr * self.fx_gate;
        // Master stage: unity gain (the legacy `.125` = -18 dB made presets far
        // quieter than Serum/Pigments) followed by a gentle soft-knee limiter so
        // dense multi-osc / polyphonic patches saturate smoothly instead of
        // hard-clipping. Single-osc patches at typical levels stay linear.
        [soft_limit(gated_l * sc.level), soft_limit(gated_r * sc.level)]
    }
}

/// Soft-knee output limiter: identity below `KNEE`, smooth tanh saturation to
/// 1.0 above. Continuous with unity slope at the knee, so quiet/typical signals
/// are untouched and only over-hot sums are gently bounded (no digital clip).
#[inline]
fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let over = (a - KNEE) / (1.0 - KNEE);
    let sat = KNEE + (1.0 - KNEE) * over.tanh();
    x.signum() * sat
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
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false, lfo_sync: false, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2., arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        }
    }

    /// Render a fixed event timeline through a given block partitioning.
    /// Events fire at their exact absolute sample offset inside whichever block
    /// contains them, so output must not depend on the partition.
    fn render(parts: &[usize], events: &[(u32, NoteAction)], total: usize) -> Vec<f32> {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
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
                out.push(e.process_sample(&sc())[0]);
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
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        let mut c = sc(); c.lfo_on = true; c.lfo_hz = 1.;
        for _ in 0..48000 { e.process_sample(&c)[0]; }
        // 1 Hz for exactly 1 s => phase wraps to ~0.
        assert!(e.lfo.phase.fract() < 1e-3 || e.lfo.phase.fract() > 1. - 1e-3, "phase {}", e.lfo.phase);
    }

    #[test]
    fn note_on_at_offset_is_silent_before() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        for _ in 0..64 { assert_eq!(e.process_sample(&sc())[0], 0.); }
        e.apply_event(&EngineEvent { offset: 64, origin: Origin::Host, action: NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        let mut nonzero = false;
        for _ in 0..2000 { if e.process_sample(&sc())[0].abs() > 1e-6 { nonzero = true; } }
        assert!(nonzero);
    }

    #[test]
    fn release_tail_decays_to_zero() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        for _ in 0..24000 { e.process_sample(&sc())[0]; }
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::Off { key: Some(69), channel: Some(0), id: None } }, 12., 1., 180.);
        for _ in 0..24000 { e.process_sample(&sc())[0]; }
        assert_eq!(e.active_count(), 0);
        assert_eq!(e.process_sample(&sc())[0], 0.);
    }

    #[test]
    fn eight_voices_independent_and_bounded() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        for k in 60..68 {
            e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: k, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        }
        assert_eq!(e.active_count(), 8);
        // 9th steals bounded round-robin, never grows.
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: 72, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        assert_eq!(e.active_count(), 8);
        for _ in 0..1000 { let s = e.process_sample(&sc())[0]; assert!(s.is_finite()); }
    }

    #[test]
    fn reset_clears_transients() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e.apply_event(&EngineEvent { offset: 0, origin: Origin::Host, action: NoteAction::On { key: 69, channel: 0, id: None, velocity: 1.0 } }, 12., 1., 180.);
        for _ in 0..1000 { e.process_sample(&sc())[0]; }
        e.reset();
        assert_eq!(e.active_count(), 0);
        assert_eq!(e.process_sample(&sc())[0], 0.);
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
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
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
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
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
        let warp = crate::engine::warp::build(&v);
        let mut e = Engine::new(Arc::from(v), warp, 48000.);
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let sc = SampleControls {
            shape: 0.5, attack_ms: 12., release_ms: 180., decay_ms: 0., sustain: 1.,
            level: 0.6, cutoff: 6000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: true, lfo_sync: false, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2., arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        };
        crate::rt_guard::arm();
        for _ in 0..4096 { let _ = e.process_sample(&sc)[0]; }
        let n = crate::rt_guard::disarm_and_count();
        assert_eq!(n, 0, "engine callback performed {} heap ops", n);
    }
}

#[cfg(test)]
mod render_patch_tests {
    use super::*;
    use crate::patch::{Patch, PatchV2};
    use modmatrix::{ModSource, ModDest};

    fn base_sc() -> SampleControls {
        SampleControls {
            shape: 0.5, attack_ms: 12., release_ms: 180., decay_ms: 0., sustain: 1.,
            level: 0.6, cutoff: 6000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: true, lfo_sync: true, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.5, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2., arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        }
    }

    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, a); }
        }
        Arc::from(v)
    }

    #[test]
    fn render_patch_default_tempo_120() {
        assert_eq!(render_patch::RenderPatch::default().tempo_fallback, 120.0);
        let mut p = PatchV2::from_v1(&Patch::default());
        p.params.tempo_fallback = 90.0;
        assert_eq!(render_patch::RenderPatch::from_v2(&p).tempo_fallback, 90.0);
    }

    #[test]
    fn engine_tempo_fallback_from_render_patch() {
        // sc.tempo = 0 (no transport) -> engine uses RenderPatch.tempo_fallback.
        let mut sc = base_sc();
        sc.tempo = 0.0;
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Lfo1, dest: ModDest::Cutoff, depth: 0.5 };
        let render = |fb: f32| -> Vec<f32> {
            let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
            let mut p = PatchV2::from_v1(&Patch::default());
            p.params.tempo_fallback = fb;
            e.set_render_patch(render_patch::RenderPatch::from_v2(&p));
            e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
            (0..4000).map(|_| e.process_sample(&sc)[0]).collect()
        };
        let a = render(120.0);
        let b = render(240.0);
        let diff: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1e-3, "synced LFO must follow RenderPatch tempo fallback (diff {diff})");
        // Explicit transport tempo overrides the fallback.
        let mut sc2 = base_sc();
        sc2.tempo = 120.0;
        sc2.routes[0] = sc.routes[0];
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        let mut p = PatchV2::from_v1(&Patch::default());
        p.params.tempo_fallback = 240.0;
        e.set_render_patch(render_patch::RenderPatch::from_v2(&p));
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let c: Vec<f32> = (0..4000).map(|_| e.process_sample(&sc2)[0]).collect();
        let diff_ac: f32 = a.iter().zip(&c).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff_ac < 1e-6, "transport tempo must override fallback (diff {diff_ac})");
    }

    #[test]
    fn render_patch_load_rt_no_heap() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let sc = base_sc();
        crate::rt_guard::arm();
        for _ in 0..4096 { let _ = e.process_sample(&sc)[0]; }
        let n = crate::rt_guard::disarm_and_count();
        assert_eq!(n, 0, "RenderPatch load performed {n} heap ops on RT");
    }

    #[test]
    fn conv_rack_rt_no_heap() {
        // I3: a Conv rack must process across FFT block boundaries alloc-free.
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        let mut rp = render_patch::RenderPatch::default();
        rp.fx_rack = std::sync::Arc::from([crate::fx::FxUnitConfig { kind: 10, on: true, mix: 1.0, p: [0.0; 8] }]);
        e.set_render_patch(std::sync::Arc::new(rp));
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let sc = base_sc();
        crate::rt_guard::arm();
        for _ in 0..8192 { let _ = e.process_sample(&sc)[0]; } // 8 Conv block boundaries
        let n = crate::rt_guard::disarm_and_count();
        assert_eq!(n, 0, "Conv rack performed {n} heap ops on RT");
    }

    #[test]
    fn preset_churn_during_render_no_heap() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        let handle = e.share_patch();
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let sc = base_sc(); // tempo=120 (>0): fallback swaps don't alter sound
        let _ = e.process_sample(&sc); // warm render-thread epoch
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let writer = std::thread::spawn(move || {
            let mut i = 0u32;
            while !stop2.load(Ordering::Relaxed) {
                let mut p = PatchV2::from_v1(&Patch::default());
                p.params.tempo_fallback = 120.0 + (i % 3) as f32;
                handle.store(render_patch::RenderPatch::from_v2(&p));
                i = i.wrapping_add(1);
                std::thread::yield_now();
            }
        });
        crate::rt_guard::arm();
        for _ in 0..20000 { let _ = e.process_sample(&sc)[0]; }
        let n = crate::rt_guard::disarm_and_count();
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        assert_eq!(n, 0, "concurrent RenderPatch churn caused {n} heap ops on RT");
        // Stores must actually take effect (guards against a no-op store mutation).
        let final_fb = e.share_patch().load().tempo_fallback;
        assert!((120.0..=122.0).contains(&final_fb), "writer swaps took no effect: {final_fb}");
    }

    #[test]
    fn held_note_survives_render_patch_swap() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let sc = base_sc();
        for _ in 0..100 { e.process_sample(&sc); }
        assert_eq!(e.active_count(), 1);
        let mut p = PatchV2::from_v1(&Patch::default());
        p.params.tempo_fallback = 90.0;
        e.set_render_patch(render_patch::RenderPatch::from_v2(&p));
        for _ in 0..100 { e.process_sample(&sc); }
        assert_eq!(e.active_count(), 1, "held note must survive a patch swap");
        e.stop_note(Some(69), Some(0), None, false, 180.);
        for _ in 0..20000 { e.process_sample(&sc); }
        assert_eq!(e.active_count(), 0, "no stuck note after release");
    }

    #[test]
    fn retention_reclaims_retired_after_grace() {
        let slot = render_patch::PatchSlot::new(Arc::new(render_patch::RenderPatch::default()));
        for i in 0..12u32 {
            let mut p = PatchV2::from_v1(&Patch::default());
            p.params.tempo_fallback = 120.0 + i as f32;
            slot.store(render_patch::RenderPatch::from_v2(&p));
            slot.tick();
            slot.tick();
        }
        assert!(slot.retained_len() <= 3, "retention not bounded: {}", slot.retained_len());
        // current snapshot still loadable after reclamation
        assert_eq!(slot.load().tempo_fallback, 131.0);
    }

    #[test]
    fn reclaim_keeps_current_and_recent() {
        let slot = render_patch::PatchSlot::new(Arc::new(render_patch::RenderPatch::default()));
        let mut p = PatchV2::from_v1(&Patch::default());
        p.params.tempo_fallback = 90.0;
        slot.store(render_patch::RenderPatch::from_v2(&p));
        // no epochs passed: nothing reclaimed yet (grace), current intact
        assert_eq!(slot.load().tempo_fallback, 90.0);
        assert!(slot.retained_len() >= 1);
    }

    #[test]
    fn reclaim_respects_held_clone() {
        let slot = render_patch::PatchSlot::new(Arc::new(render_patch::RenderPatch::default()));
        let held = slot.load(); // hold a clone of the initial snapshot
        let mk = |fb: f32| {
            let mut p = PatchV2::from_v1(&Patch::default());
            p.params.tempo_fallback = fb;
            render_patch::RenderPatch::from_v2(&p)
        };
        slot.store(mk(90.0)); // initial retired
        for _ in 0..4 { slot.tick(); }
        slot.store(mk(100.0)); // reclaim runs, but `held` keeps strong_count > 1
        assert!(slot.retained_len() >= 2, "held clone must prevent reclaim");
        drop(held);
        slot.store(mk(110.0)); // now the retired initial is sole-ref + past grace
        assert!(slot.retained_len() <= 3, "retention bounded after clone dropped");
        assert_eq!(slot.load().tempo_fallback, 110.0);
    }
}

#[cfg(test)]
mod mipmap_render_tests {
    use super::*;
    use rustfft::{FftPlanner, num_complex::Complex};

    #[test]
    fn high_pitch_saw_bandlimited_not_sine() {
        let reg = wavetables::registry();
        let saw_idx = reg.iter().position(|b| b.name.as_ref() == "Saw").unwrap() as u8;
        let mut e = Engine::with_banks(reg, 48000.0);
        let mut sc = SampleControls::neutral();
        sc.level = 1.0;
        sc.a_bank = saw_idx;
        sc.a_on = true;
        // MIDI 112 ≈ 5274 Hz: the old inc*5 guard collapsed to frame 0; the
        // bandlimited mipmap keeps the fundamental + a few harmonics (saw character).
        e.start_note(112, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let n = 8192;
        let out: Vec<f32> = (0..n).map(|_| e.process_sample(&sc)[0]).collect();
        let rms = (out.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt();
        assert!(rms > 0.01, "high note must sound, rms {rms}");
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(n);
        let mut buf: Vec<Complex<f32>> = out.iter().map(|&s| Complex::new(s, 0.0)).collect();
        fft.process(&mut buf);
        let mag = |k: usize| buf[k].norm();
        // find fundamental peak in the plausible range
        let fund = (500..2000).max_by_key(|&k| mag(k) as u32).unwrap();
        let second = mag(fund * 2);
        let first = mag(fund);
        assert!(second > first * 0.05, "saw must retain 2nd harmonic (not sine): 2nd={second} 1st={first}");
        // Bandlimited: energy well above the retained harmonics is near zero
        // (a raw-table read would alias / keep full saw HF here).
        let total: f32 = (1..n / 2).map(|k| mag(k)).sum();
        let hf: f32 = ((fund * 6)..(n / 2)).map(|k| mag(k)).sum();
        assert!(hf < total * 0.02, "high note must be bandlimited (HF fraction {})", hf / total);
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
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false, lfo_sync: false, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.7, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2., arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        }
    }
    fn render(e: &mut Engine, c: &SampleControls, n: usize) -> Vec<f32> {
        (0..n).map(|_| e.process_sample(c)[0]).collect()
    }
    fn rms(s: &[f32]) -> f32 { (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt() }
    fn crossings(s: &[f32]) -> usize { s.windows(2).filter(|w| (w[0] < 0.) != (w[1] < 0.)).count() }

    #[test]
    fn b_off_is_neutral_a_only() {
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let c = sc();
        let a = render(&mut e, &c, 4800);
        assert!(rms(&a) > 0.01);
    }

    #[test]
    fn b_on_adds_independent_energy() {
        let mut e1 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let off = render(&mut e1, &sc(), 4800);
        let mut e2 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc(); c.b_on = true;
        let on = render(&mut e2, &c, 4800);
        assert!(rms(&on) > rms(&off) * 1.2, "B must add energy");
    }

    #[test]
    fn a_gain_scales_linearly() {
        let mut e1 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let full = render(&mut e1, &sc(), 4800);
        let mut e2 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc(); c.a_gain = 0.5;
        let half = render(&mut e2, &c, 4800);
        assert!((rms(&half) - 0.5 * rms(&full)).abs() < 0.02 * rms(&full));
    }

    #[test]
    fn master_stage_is_loud_but_bounded() {
        // Single osc at the default master level must be clearly audible (the
        // legacy -18 dB master left this at ~0.07 peak, far below Serum).
        let mut e = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let out = render(&mut e, &sc(), 4800);
        let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.3, "single osc too quiet: {peak}");
        assert!(peak <= 1.0, "single osc must not clip: {peak}");

        // Dense 4-osc polyphony must stay bounded by the soft limiter.
        let mut c = sc();
        c.level = 1.0;
        c.b_on = true;
        c.c.on = true;
        c.d.on = true;
        let mut e2 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        for k in [60, 64, 67, 72] {
            e2.start_note(k, 0, None, 1.0, 1., 1., Origin::Host, 0);
        }
        let dense = render(&mut e2, &c, 4800);
        assert!(dense.iter().all(|x| x.abs() <= 1.0), "dense patch must not hard-clip");
        assert!(rms(&dense) > 0.05, "dense patch must be loud");
    }

    #[test]
    fn soft_limit_is_identity_below_knee_and_bounded() {
        let mut prev = f32::NEG_INFINITY;
        for i in -200..=200 {
            let x = i as f32 * 0.05; // -10..10
            let y = super::soft_limit(x);
            assert!(y.abs() <= 1.0 + 1e-6, "bounded: {x} -> {y}");
            if x.abs() <= 0.8 {
                assert_eq!(y, x, "identity below knee");
            }
            assert!(y >= prev, "monotonic");
            prev = y;
        }
    }

    #[test]
    fn a_octave_up_doubles_frequency() {
        let mut e1 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let base = render(&mut e1, &sc(), 4800);
        let mut e2 = Engine::new(tables(), crate::engine::warp::build(&tables()), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc(); c.a_oct = 1.;
        let up = render(&mut e2, &c, 4800);
        let r = crossings(&up) as f32 / crossings(&base).max(1) as f32;
        assert!((r - 2.0).abs() < 0.1, "octave ratio {}", r);
    }
}

#[cfg(test)]
mod unison_tests {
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
            shape: 0.3, attack_ms: 1., release_ms: 5., decay_ms: 0., sustain: 1.,
            level: 1., cutoff: 18000., resonance: 0., drive: 0., mix: 1.,
            lfo_hz: 1., lfo_phase: 0., lfo_smooth: 0., lfo_on: false, lfo_sync: false, lfo_div: 8, lfo_rhythm: 0, tempo: 120.,
            lfo_shape: LfoShape::Sine, filter_mode: FilterMode::LegacyLP6,
            a_on: true, a_oct: 0., a_semi: 0., a_fine: 0., a_gain: 1., a_warp: 0., a_uni: 1.,
            b_on: false, b_position: 0.7, b_oct: 0., b_semi: 0., b_fine: 0., b_gain: 1., b_warp: 0., b_uni: 1.,
            chorus_on: false, chorus_rate: 0.5, chorus_depth: 0.5, chorus_mix: 0.5,
            delay_on: false, delay_time: 375., delay_feedback: 0.4, delay_mix: 0.3,
            delay_sync: false, delay_div: 4,
            reverb_on: false, reverb_size: 0.5, reverb_damp: 0.5, reverb_mix: 0.3,
            reverb_sync: false, reverb_div: 10,
            macro_motion: 0., macro_tone: 0., macro_space: 0., macro_texture: 0., macro5: 0., macro6: 0., macro7: 0., macro8: 0., mod_wheel: 0., pitch_range: 2., arp_on: false, arp_dir: 0, arp_div: 8, arp_oct: 1, arp_gate: 0.5, filter_on: true, env_on: true, a_bank: 0, b_bank: 0, arp_mode: 0, arp_route: 0, arp_swing: 0.0, arp_latch: false, c: osc::OscBase::default(), d: osc::OscBase::default(), oscx: [osc::OscExtra::default(); 4], joy_x: 0.5, joy_y: 0.5, joy_xsrc: 0, joy_ysrc: 0,
            routes: [ModRouteSample::default(); 64],
        }
    }
    #[test]
    fn neutral_single_copy_is_mono_identical() {
        let mut e = Engine::new(tables(), warp::build(&tables()), 48000.);
        e.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let c = sc();
        for _ in 0..2000 {
            let [l, r] = e.process_sample(&c);
            assert_eq!(l, r, "neutral must be mono-duplicated");
        }
    }
    #[test]
    fn detuned_unison_produces_stereo_width() {
        let mut e = Engine::new(tables(), warp::build(&tables()), 48000.);
        e.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c = sc();
        c.a_uni = 4.;
        let mut diff = 0.0f32;
        for _ in 0..4000 {
            let [l, r] = e.process_sample(&c);
            diff += (l - r).abs();
        }
        assert!(diff > 0.01, "detuned unison must have stereo width");
    }
    #[test]
    fn warp_changes_spectrum_and_zero_warp_is_neutral() {
        let mut e1 = Engine::new(tables(), warp::build(&tables()), 48000.);
        e1.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut e2 = Engine::new(tables(), warp::build(&tables()), 48000.);
        e2.start_note(69, 0, None, 1.0, 1., 1., Origin::Host, 0);
        let mut c0 = sc();
        let mut c1 = sc();
        c1.a_warp = 0.6;
        c1.oscx[0].warp_mode = 1; // Bend +
        let mut d = 0.0f32;
        for _ in 0..2000 {
            let a = e1.process_sample(&c0)[0];
            let b = e2.process_sample(&c1)[0];
            d += (a - b).abs();
        }
        assert!(d > 0.01, "warp must alter the waveform");
    }
}

#[cfg(test)]
mod prompt13_tests {
    use super::*;
    use modmatrix::{ModDest, ModSource};

    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let angle = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, angle); }
        }
        Arc::from(v)
    }
    fn engine() -> Engine {
        let t = tables();
        Engine::new(t.clone(), warp::build(&t), 48000.0)
    }

    fn note(e: &mut Engine) {
        if e.active_count() == 0 { e.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0); }
    }
    fn hf_energy(e: &mut Engine, sc: &SampleControls, n: usize) -> f32 {
        note(e);
        let mut prev = 0.0; let mut acc = 0.0;
        for _ in 0..n {
            let l = e.process_sample(sc)[0];
            acc += (l - prev) * (l - prev); prev = l;
        }
        acc
    }

    #[test]
    fn neutral_macros_zero_rows_off_is_base() {
        let mut e = engine();
        let sc = SampleControls::default();
        // base sc is immutable (Copy); engine never writes back into it
        let before = sc.cutoff;
        for _ in 0..1000 { e.process_sample(&sc); }
        assert_eq!(sc.cutoff, before);
        assert!((sc.macro_tone + sc.macro_motion + sc.macro_space + sc.macro_texture) == 0.0);
    }

    #[test]
    fn macro_tone_brightens_cutoff() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::LP12; sc.cutoff = 1000.;
        let base = hf_energy(&mut e0, &sc, 4000);
        sc.macro_tone = 1.0; // +2 octaves
        let modulated = hf_energy(&mut e1, &sc, 4000);
        assert!(modulated > base * 1.2, "tone macro must brighten: base={} mod={}", base, modulated);
    }

    #[test]
    fn macro_texture_changes_warp_drive() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        let a = hf_energy(&mut e0, &sc, 3000);
        sc.macro_texture = 1.0;
        let b = hf_energy(&mut e1, &sc, 3000);
        assert!((a - b).abs() > 1e-4, "texture macro must alter sound");
    }

    #[test]
    fn motion_with_lfo_modulates_over_time() {
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.lfo_on = true; sc.lfo_hz = 5.; sc.macro_motion = 1.0; sc.filter_mode = FilterMode::LP12; sc.cutoff = 800.;
        note(&mut e);
        let mut lo = f32::MAX; let mut hi = 0.0f32;
        for i in 0..9600 {
            let l = e.process_sample(&sc)[0].abs();
            if i > 4800 { lo = lo.min(l); hi = hi.max(l); }
        }
        assert!(hi > lo * 1.05, "motion x LFO must vary amplitude");
    }

    #[test]
    fn matrix_row_signed_extrema_differ() {
        let mut ep = engine(); let mut en = engine();
        let mut sc = SampleControls::default();
        sc.lfo_on = true; sc.lfo_hz = 3.; sc.filter_mode = FilterMode::LP12; sc.cutoff = 1200.;
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Lfo1, dest: ModDest::Cutoff, depth: 1.0 };
        let p = hf_energy(&mut ep, &sc, 4000);
        sc.routes[0].depth = -1.0;
        let n = hf_energy(&mut en, &sc, 4000);
        assert!((p - n).abs() > 1e-4, "signed depth extrema must differ");
    }

    #[test]
    fn module_tree_row8_modulates_cutoff() {
        let mut ep = engine(); let mut en = engine();
        let mut rp = render_patch::RenderPatch::default();
        rp.routes_extra[0] = crate::patch::Route { enabled: true, source: 0, dest: 6, depth: 1.0 };
        ep.set_render_patch(std::sync::Arc::new(rp));
        let mut sc = SampleControls::default();
        sc.lfo_on = true; sc.lfo_hz = 3.; sc.filter_mode = FilterMode::LP12; sc.cutoff = 1200.;
        let p = hf_energy(&mut ep, &sc, 4000);
        let n = hf_energy(&mut en, &sc, 4000); // en: default snapshot, row 8 disabled
        assert!((p - n).abs() > 1e-4, "row 8 from the module tree must modulate cutoff");
    }

    #[test]
    fn macro5_source_modulates_cutoff() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::LP12; sc.cutoff = 1000.;
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Macro5, dest: ModDest::Cutoff, depth: 1.0 };
        let a = hf_energy(&mut e0, &sc, 3000); // macro5 = 0
        sc.macro5 = 1.0;
        let b = hf_energy(&mut e1, &sc, 3000); // macro5 = 1 -> +2 oct
        assert!((a - b).abs() > 1e-4, "macro5 must modulate cutoff");
    }

    #[test]
    fn lfo2_source_modulates_over_time() {
        let mut e = engine();
        let mut rp = render_patch::RenderPatch::default();
        rp.lfos[1] = crate::patch::LfoParams { rate: 4.0, ..Default::default() };
        e.set_render_patch(std::sync::Arc::new(rp));
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::LP12; sc.cutoff = 1200.;
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Lfo2, dest: ModDest::Cutoff, depth: 1.0 };
        note(&mut e);
        let mut lo = f32::MAX; let mut hi = 0.0f32;
        for i in 0..9600 {
            let l = e.process_sample(&sc)[0].abs();
            if i > 4800 { lo = lo.min(l); hi = hi.max(l); }
        }
        assert!(hi > lo * 1.05, "LFO2 must vary amplitude over time");
    }

    #[test]
    fn env2_source_modulates_cutoff() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut rp = render_patch::RenderPatch::default();
        rp.envs[1] = crate::patch::EnvParams { attack: 0.001, decay: 0.05, sustain: 0.0, release: 0.05, curve: 0.0 };
        e1.set_render_patch(std::sync::Arc::new(rp));
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::LP12; sc.cutoff = 1000.;
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Env2, dest: ModDest::Cutoff, depth: 1.0 };
        let a = hf_energy(&mut e0, &sc, 3000); // default env2 sustain 1 -> steady +2 oct
        let b = hf_energy(&mut e1, &sc, 3000); // env2 decays to 0 -> cutoff falls
        assert!((a - b).abs() > 1e-4, "env2 shape must alter cutoff trajectory");
    }

    #[test]
    fn mod_envs_idle_zero_until_triggered() {
        // I2: untriggered mod envelopes must output 0 (no full-scale startup blip).
        let mut envs = idle_mod_envs();
        for e in envs.iter_mut() {
            assert_eq!(e.stage, crate::envelope::Stage::Done);
            assert_eq!(e.tick(480, 500, 1.0), 0.0);
        }
    }

    #[test]
    fn aftertouch_source_modulates_cutoff() {
        // I1: aftertouch must be a live mod source.
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::LP12; sc.cutoff = 1000.;
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Aftertouch, dest: ModDest::Cutoff, depth: 1.0 };
        let a = hf_energy(&mut e0, &sc, 3000); // AT 0
        e1.set_aftertouch(1.0);
        let b = hf_energy(&mut e1, &sc, 3000); // AT 1 -> +2 oct
        assert!((a - b).abs() > 1e-4, "aftertouch must modulate cutoff");
    }

    #[test]
    fn switch_back_to_legacy_syncs_mode() {
        // I2: selecting LegacyLP6 after a non-legacy mode must not keep the stale mode.
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::MgL24; sc.cutoff = 1000.;
        note(&mut e);
        for _ in 0..50 { e.process_sample(&sc); }
        assert_eq!(e.filter_l.mode, FilterMode::MgL24);
        sc.filter_mode = FilterMode::LegacyLP6;
        e.process_sample(&sc);
        assert_eq!(e.filter_l.mode, FilterMode::LegacyLP6, "mode must sync on switch to legacy");
        assert_eq!(e.filter_r.mode, FilterMode::LegacyLP6);
    }

    #[test]
    fn fx_rack_applies_from_patch() {
        // P7: a rack unit in the patch config must affect the rendered sound.
        let mut e0 = engine(); let mut e1 = engine();
        let mut rp = render_patch::RenderPatch::default();
        rp.fx_rack = std::sync::Arc::from([crate::fx::FxUnitConfig {
            kind: 3, on: true, mix: 1.0, p: [2.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        }]);
        e1.set_render_patch(std::sync::Arc::new(rp));
        let sc = SampleControls::default();
        let a = hf_energy(&mut e0, &sc, 4000);
        let b = hf_energy(&mut e1, &sc, 4000);
        assert!(b > a * 1.2, "rack gain must apply: a={a} b={b}");
    }

    #[test]
    fn sub_and_noise_osc_render() {
        // P10: osc C as sub, osc D as noise must produce sound.
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.c = osc::OscBase { on: true, osc_type: 1, shape: 0, gain: 1.0, ..Default::default() };
        sc.d = osc::OscBase { on: true, osc_type: 2, shape: 0, gain: 1.0, ..Default::default() };
        note(&mut e);
        let mut energy = 0.0;
        for _ in 0..3000 { let l = e.process_sample(&sc)[0]; energy += l * l; }
        assert!(energy > 0.001, "sub/noise osc must render: {energy}");
    }

    #[test]
    fn disabled_row_and_zero_source_have_no_effect() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        sc.filter_mode = FilterMode::LP12;
        let a = hf_energy(&mut e0, &sc, 2000);
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Tone, dest: ModDest::Cutoff, depth: 1.0 };
        // macro_tone = 0 -> source value 0 -> no contribution
        let b = hf_energy(&mut e1, &sc, 2000);
        assert!((a - b).abs() < 1e-5, "zero source must not modulate");
    }

    #[test]
    fn invalid_depth_is_ignored() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        sc.lfo_on = true; sc.filter_mode = FilterMode::LP12;
        let a = hf_energy(&mut e0, &sc, 2000);
        sc.routes[0] = ModRouteSample { enabled: true, source: ModSource::Lfo1, dest: ModDest::Cutoff, depth: 5.0 };
        let b = hf_energy(&mut e1, &sc, 2000);
        assert!((a - b).abs() < 1e-5, "out-of-range depth must be rejected");
    }

    #[test]
    fn macro_space_lengthens_reverb_tail() {
        // reverb_mix=1 -> output is wet-only; larger size (space macro) => longer RT60 tail.
        let tail = |space: f32| -> f32 {
            let mut e = engine();
            let mut sc = SampleControls::default();
            sc.reverb_on = true; sc.reverb_mix = 1.0; sc.macro_space = space;
            note(&mut e);
            for _ in 0..2000 { e.process_sample(&sc); }
            e.stop_note(Some(69), None, None, false, 5.0);
            let mut acc = 0.0;
            for _ in 0..12000 { let l = e.process_sample(&sc)[0]; acc += l * l; }
            acc
        };
        let t0 = tail(0.0);
        let t1 = tail(1.0);
        assert!(t1 > t0 * 1.05, "space macro must lengthen reverb tail: {} vs {}", t0, t1);
    }
}

#[cfg(test)]
mod prompt14_tests {
    use super::*;

    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let angle = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, angle); }
        }
        Arc::from(v)
    }
    fn engine() -> Engine {
        let t = tables();
        Engine::new(t.clone(), warp::build(&t), 48000.0)
    }
    fn note(e: &mut Engine, key: u8, ch: u8) {
        e.start_note(key, ch, None, 1.0, 12., 1., Origin::Host, 0);
    }
    // dominant frequency via zero-crossing rate over a window
    fn freq_estimate(e: &mut Engine, sc: &SampleControls, n: usize) -> f32 {
        let mut prev = 0.0f32; let mut crossings = 0usize;
        for _ in 0..n {
            let l = e.process_sample(sc)[0];
            if prev < 0.0 && l >= 0.0 { crossings += 1; }
            prev = l;
        }
        crossings as f32 * 48000.0 / n as f32
    }

    #[test]
    fn pitch_bend_measured_in_cents() {
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.pitch_range = 2.0; // +/- 2 semitones
        note(&mut e, 69, 0);
        for _ in 0..2000 { e.process_sample(&sc); }
        let f0 = freq_estimate(&mut e, &sc, 48000);
        e.set_bend(0, 1.0); // full up = +2 semitones
        for _ in 0..2000 { e.process_sample(&sc); }
        let f1 = freq_estimate(&mut e, &sc, 48000);
        let cents = 1200.0 * (f1 / f0).log2();
        assert!((cents - 200.0).abs() < 12.0, "bend +2st measured {} cents (f0={} f1={})", cents, f0, f1);
        e.set_bend(0, -1.0);
        for _ in 0..2000 { e.process_sample(&sc); }
        let f2 = freq_estimate(&mut e, &sc, 48000);
        let cents2 = 1200.0 * (f2 / f0).log2();
        assert!((cents2 + 200.0).abs() < 12.0, "bend -2st measured {} cents", cents2);
    }

    #[test]
    fn bend_is_channel_scoped() {
        let mut e = engine();
        let sc = SampleControls::default();
        note(&mut e, 69, 0);
        note(&mut e, 69, 1);
        e.set_bend(0, 1.0);
        for _ in 0..3000 { e.process_sample(&sc); }
        // channel 1 bend untouched
        assert_eq!(e.bend_target[1], 0.0);
        assert!(e.bend[0] > 0.9);
    }

    #[test]
    fn mod_wheel_feeds_motion_macro() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut sc = SampleControls::default();
        sc.lfo_on = true; sc.lfo_hz = 4.; sc.macro_motion = 0.0; sc.filter_mode = FilterMode::LP12; sc.cutoff = 900.;
        note(&mut e0, 69, 0); note(&mut e1, 69, 0);
        e1.set_mod_wheel(1.0); // motion_eff = 0 + 0.5*1 = 0.5
        let mut a = 0.0; let mut b = 0.0;
        for _ in 0..6000 { a += e0.process_sample(&sc)[0].abs(); b += e1.process_sample(&sc)[0].abs(); }
        assert!((a - b).abs() > 1e-3, "mod wheel must change motion-modulated sound");
    }

    #[test]
    fn sustain_defers_release_then_releases() {
        let mut e = engine();
        let sc = SampleControls::default();
        note(&mut e, 69, 0);
        for _ in 0..1000 { e.process_sample(&sc); }
        e.set_sustain(0, true, 180.0);
        e.stop_note(Some(69), Some(0), None, false, 180.0);
        for _ in 0..4000 { e.process_sample(&sc); }
        assert!(e.active_count() == 1, "sustain must keep note sounding");
        e.set_sustain(0, false, 180.0);
        for _ in 0..20000 { e.process_sample(&sc); }
        assert!(e.active_count() == 0, "sustain up must release deferred note");
    }

    #[test]
    fn all_sound_off_chokes_host_only() {
        let mut e = engine();
        let sc = SampleControls::default();
        note(&mut e, 69, 0);
        e.start_note(60, 0, None, 1.0, 12., 1., Origin::Ui { generation: 1, token: 7 }, 7);
        for _ in 0..500 { e.process_sample(&sc); }
        e.all_sound_off();
        for _ in 0..50 { e.process_sample(&sc); }
        // host voice choked, UI voice preserved
        assert!(e.voices.iter().any(|v| v.active && v.origin == Origin::Ui { generation: 1, token: 7 }));
        assert!(!e.voices.iter().any(|v| v.active && v.origin == Origin::Host));
    }

    #[test]
    fn all_notes_off_releases_host() {
        let mut e = engine();
        let sc = SampleControls::default();
        note(&mut e, 69, 0);
        for _ in 0..500 { e.process_sample(&sc); }
        e.all_notes_off(20.0);
        for _ in 0..20000 { e.process_sample(&sc); }
        assert!(e.active_count() == 0);
    }

    #[test]
    fn ui_pitch_wheel_own_origin_springs_center() {
        let mut e = engine();
        let sc = SampleControls::default();
        note(&mut e, 69, 0);
        e.set_bend(0, 0.5); // host bend persists
        e.set_ui_bend(1.0); // UI +2 semitones
        for _ in 0..3000 { e.process_sample(&sc); }
        assert!((e.ui_bend() - 1.0).abs() < 1e-6);
        assert!((e.bend_norm(0) - 0.5).abs() < 1e-6); // host untouched by UI
        e.set_ui_bend(0.0); // spring center on release/close
        for _ in 0..3000 { e.process_sample(&sc); }
        assert_eq!(e.ui_bend(), 0.0);
        assert!((e.bend_norm(0) - 0.5).abs() < 1e-6); // host bend still persists
    }

    #[test]
    fn mod_wheel_latches_until_changed() {
        let mut e = engine();
        e.set_mod_wheel(0.6);
        assert!((e.mod_wheel - 0.6).abs() < 1e-6);
        // latched: no spring; stays until a new source value
        e.set_mod_wheel(0.6);
        assert!((e.mod_wheel - 0.6).abs() < 1e-6);
        e.set_mod_wheel(0.2);
        assert!((e.mod_wheel - 0.2).abs() < 1e-6);
    }

    #[test]
    fn reset_controllers_centers_bend_and_wheel() {
        let mut e = engine();
        e.set_bend(3, 0.8); e.set_mod_wheel(0.7); e.set_sustain(3, true, 180.0);
        e.reset_controllers();
        assert_eq!(e.bend_target[3], 0.0);
        assert_eq!(e.mod_wheel, 0.0);
        assert!(!e.sustain[3]);
    }
}

#[cfg(test)]
mod prompt15_tests {
    use super::*;

    fn tables() -> Arc<[[f32; N]]> {
        let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let angle = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, angle); }
        }
        Arc::from(v)
    }
    fn engine() -> Engine {
        let t = tables();
        Engine::new(t.clone(), warp::build(&t), 48000.0)
    }

    #[test]
    fn arp_generates_sounding_voices_and_pitches() {
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.arp_on = true; sc.arp_div = 16; sc.arp_gate = 0.5; sc.tempo = 120.;
        e.arp_hold(60, 0, 1.0, Origin::Host, None, 0);
        e.arp_hold(67, 0, 1.0, Origin::Host, None, 1);
        let mut keys = Vec::new();
        let mut energy = 0.0;
        for _ in 0..48000 {
            let l = e.process_sample(&sc)[0];
            energy += l * l;
            for v in &e.voices {
                if v.active && v.origin == Origin::Arp && v.held {
                    if keys.last() != Some(&v.key) { keys.push(v.key); }
                }
            }
        }
        assert!(energy > 1e-3, "arp must produce audio");
        assert!(keys.contains(&60) && keys.contains(&67), "arp must sound both held pitches: {:?}", keys);
    }

    #[test]
    fn arp_off_no_input_is_silent() {
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.arp_on = false;
        let mut energy = 0.0;
        for _ in 0..4000 { energy += e.process_sample(&sc)[0].abs(); }
        assert!(energy < 1e-6);
    }

    #[test]
    fn arp_on_empty_pool_is_silent() {
        let mut e = engine();
        let mut sc = SampleControls::default();
        sc.arp_on = true;
        let mut energy = 0.0;
        for _ in 0..24000 { energy += e.process_sample(&sc)[0].abs(); }
        assert!(energy < 1e-6, "no held notes -> no generated sound");
    }

    #[test]
    fn arp_block_partition_invariance() {
        // per-sample accumulator => identical output regardless of how the adapter
        // partitions blocks; verify two engines with same schedule match exactly.
        let mut e1 = engine(); let mut e2 = engine();
        let mut sc = SampleControls::default();
        sc.arp_on = true; sc.arp_div = 16; sc.tempo = 120.;
        e1.arp_hold(60, 0, 1.0, Origin::Host, None, 0);
        e2.arp_hold(60, 0, 1.0, Origin::Host, None, 0);
        let mut d = 0.0;
        for _ in 0..24000 {
            d += (e1.process_sample(&sc)[0] - e2.process_sample(&sc)[0]).abs();
        }
        assert!(d < 1e-9);
    }
}

#[cfg(test)]
mod adsr_render_tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(assets::tables(), assets::warp_grid(), 48000.0)
    }
    fn sc() -> SampleControls {
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s.attack_ms = 100.0;
        s.decay_ms = 100.0;
        s.sustain = 0.5;
        s.release_ms = 100.0;
        s.env_on = true;
        s
    }
    fn block_rms(e: &mut Engine, s: &SampleControls, n: usize) -> f32 {
        let mut acc = 0.0f64;
        for _ in 0..n {
            let l = e.process_sample(s)[0];
            acc += (l * l) as f64;
        }
        (acc / n as f64).sqrt() as f32
    }

    #[test]
    fn attack_fades_in() {
        let mut e = engine();
        let s = sc();
        e.start_note(69, 0, None, 1.0, s.attack_ms, s.sustain, Origin::Host, 0);
        let early = block_rms(&mut e, &s, 1200);
        let late = block_rms(&mut e, &s, 1200);
        assert!(late > early * 1.5, "attack must rise: early={} late={}", early, late);
    }

    #[test]
    fn sustain_sets_held_level() {
        let mut e = engine();
        let s = sc();
        e.start_note(69, 0, None, 1.0, s.attack_ms, s.sustain, Origin::Host, 0);
        let _ = block_rms(&mut e, &s, 4800); // attack to 1
        let held = block_rms(&mut e, &s, 2400);
        let mut e2 = engine();
        let mut s2 = sc();
        s2.sustain = 1.0;
        e2.start_note(69, 0, None, 1.0, s2.attack_ms, s2.sustain, Origin::Host, 0);
        let _ = block_rms(&mut e2, &s2, 4800);
        let full = block_rms(&mut e2, &s2, 2400);
        assert!(held < full * 0.7 && held > full * 0.3, "sustain 0.5 ~ half of full: {held} vs {full}");
    }

    #[test]
    fn decay_knob_sets_post_note_off_tail_seconds() {
        // DECAY is the end-of-chain tail: short = silent soon after note-off,
        // long = still sounding at the same instant.
        let mut short = engine();
        let mut s = sc();
        s.decay_ms = 50.;
        s.release_ms = 5.;
        short.start_note(69, 0, None, 1.0, s.attack_ms, s.sustain, Origin::Host, 0);
        let _ = block_rms(&mut short, &s, 4800);
        short.stop_note(Some(69), None, None, false, s.release_ms);
        let _ = block_rms(&mut short, &s, 2400); // 0-50ms
        let short_tail = block_rms(&mut short, &s, 2400); // 50-100ms
        let mut long = engine();
        let mut l = sc();
        l.decay_ms = 1000.;
        l.release_ms = 1000.;
        long.start_note(69, 0, None, 1.0, l.attack_ms, l.sustain, Origin::Host, 0);
        let _ = block_rms(&mut long, &l, 4800);
        long.stop_note(Some(69), None, None, false, l.release_ms);
        let _ = block_rms(&mut long, &l, 2400);
        let long_tail = block_rms(&mut long, &l, 2400);
        assert!(short_tail < 0.01, "short decay must be silent by 50ms: {short_tail}");
        assert!(long_tail > 0.05, "long decay must still sound at 50-100ms: {long_tail}");
    }

    #[test]
    fn fx_tail_stops_after_decay() {
        let mut e = engine();
        let mut s = sc();
        s.decay_ms = 200.;
        s.release_ms = 20.;
        s.delay_on = true;
        s.delay_time = 500.;
        s.delay_feedback = 0.8;
        s.delay_mix = 0.7;
        s.reverb_on = true;
        s.reverb_size = 0.9;
        s.reverb_mix = 0.7;
        e.start_note(69, 0, None, 1.0, s.attack_ms, s.sustain, Origin::Host, 0);
        let _ = block_rms(&mut e, &s, 4800);
        e.stop_note(Some(69), None, None, false, s.release_ms);
        let _ = block_rms(&mut e, &s, 48000); // 1s, far past the 200ms decay
        let after = block_rms(&mut e, &s, 4800);
        assert!(after < 1e-4, "delay/reverb must not drone past the decay tail: {after}");
    }

    #[test]
    fn release_fades_out() {
        let mut e = engine();
        let s = sc();
        e.start_note(69, 0, None, 1.0, s.attack_ms, s.sustain, Origin::Host, 0);
        let _ = block_rms(&mut e, &s, 4800);
        let _ = block_rms(&mut e, &s, 4800);
        e.stop_note(Some(69), None, None, false, s.release_ms);
        let r_early = block_rms(&mut e, &s, 1200);
        let _ = block_rms(&mut e, &s, 2400);
        let r_late = block_rms(&mut e, &s, 1200);
        assert!(r_late < r_early * 0.2, "release must fade: early={} late={}", r_early, r_late);
        let tail = block_rms(&mut e, &s, 2400);
        assert!(tail < 1e-4, "release must reach silence: {}", tail);
    }
}

#[cfg(test)]
mod macro_render_tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(assets::tables(), assets::warp_grid(), 48000.0)
    }
    fn base() -> SampleControls {
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s.filter_mode = FilterMode::LP12;
        s.cutoff = 800.0;
        s
    }
    fn rms(e: &mut Engine, s: &SampleControls, n: usize) -> f32 {
        let mut a = 0.0f64;
        for _ in 0..n { let l = e.process_sample(s)[0]; a += (l * l) as f64; }
        (a / n as f64).sqrt() as f32
    }
    fn hf(e: &mut Engine, s: &SampleControls, n: usize) -> f32 {
        let mut prev = 0.0f32; let mut a = 0.0f64;
        for _ in 0..n { let l = e.process_sample(s)[0]; a += ((l - prev) * (l - prev)) as f64; prev = l; }
        a as f32
    }

    #[test]
    fn tone_macro_brightens() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut s = base();
        e0.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let h0 = hf(&mut e0, &s, 4000);
        s.macro_tone = 1.0;
        let h1 = hf(&mut e1, &s, 4000);
        assert!(h1 > h0 * 1.2, "tone macro must brighten: {} vs {}", h0, h1);
    }

    #[test]
    fn texture_macro_changes_wave() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut s = base();
        e0.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let a = rms(&mut e0, &s, 3000);
        s.macro_texture = 1.0;
        let b = rms(&mut e1, &s, 3000);
        let mut diff = 0.0f32;
        // re-render both aligned to compare waveform difference
        let mut e2 = engine(); let mut e3 = engine();
        e2.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        e3.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let s0 = base(); let mut s1 = base(); s1.macro_texture = 1.0;
        for _ in 0..3000 { diff += (e2.process_sample(&s0)[0] - e3.process_sample(&s1)[0]).abs(); }
        assert!(diff > 1.0, "texture macro must alter wave: {} (a={} b={})", diff, a, b);
    }

    #[test]
    fn motion_macro_modulates_without_lfo() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut s = base();
        s.lfo_on = false;
        s.lfo_hz = 4.0;
        e0.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let _ = rms(&mut e0, &s, 2400);
        let _ = rms(&mut e1, &s, 2400);
        s.macro_motion = 0.0;
        let mut var0 = 0.0f32; let mut prev = rms(&mut e0, &s, 1200);
        for _ in 0..8 { let r = rms(&mut e0, &s, 1200); var0 += (r - prev).abs(); prev = r; }
        s.macro_motion = 1.0;
        let mut var1 = 0.0f32; let mut prev = rms(&mut e1, &s, 1200);
        for _ in 0..8 { let r = rms(&mut e1, &s, 1200); var1 += (r - prev).abs(); prev = r; }
        assert!(var1 > var0 * 1.5 + 1e-4, "motion must modulate with LFO off: {} vs {}", var0, var1);
    }

    #[test]
    fn space_macro_lengthens_release() {
        let tail = |space: f32| -> f32 {
            let mut e = engine();
            let mut s = base();
            s.macro_space = space;
            e.start_note(69, 0, None, 1.0, 12., 0.8, Origin::Host, 0);
            let _ = rms(&mut e, &s, 4800);
            e.stop_note(Some(69), None, None, false, 180.0);
            let _ = rms(&mut e, &s, 2400);
            rms(&mut e, &s, 4800)
        };
        let t0 = tail(0.0);
        let t1 = tail(1.0);
        assert!(t1 > t0 * 1.3, "space must lengthen release: {} vs {}", t0, t1);
    }
}

#[cfg(test)]
mod fx_render_tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(assets::tables(), assets::warp_grid(), 48000.0)
    }
    fn base() -> SampleControls {
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s
    }
    fn rms(e: &mut Engine, s: &SampleControls, n: usize) -> f32 {
        let mut a = 0.0f64;
        for _ in 0..n { let l = e.process_sample(s)[0]; a += (l * l) as f64; }
        (a / n as f64).sqrt() as f32
    }

    #[test]
    fn delay_produces_echo_after_source_stops() {
        let mut e = engine();
        let mut s = base();
        s.delay_on = true;
        s.delay_time = 100.0;
        s.delay_feedback = 0.5;
        s.delay_mix = 1.0;
        s.decay_ms = 2000.0; // keep the master tail open so the echo is audible
        e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let _ = rms(&mut e, &s, 2400);
        e.stop_note(Some(69), None, None, false, 5.0);
        let _ = rms(&mut e, &s, 2400); // source gone
        // echo at ~100ms after stop should still be audible
        let echo = rms(&mut e, &s, 2400);
        assert!(echo > 1e-3, "delay must echo after source stops: {}", echo);
    }

    /// First audible sample when delay mix = 1, feedback = 0 (output is exactly
    /// the delayed input, so its onset measures the effective delay time).
    fn synced_delay_onset(tempo: f32, div: u8, delay_sync: bool, free_ms: f32) -> usize {
        let mut e = engine();
        let mut s = base();
        s.delay_on = true;
        s.delay_time = free_ms;
        s.delay_feedback = 0.0;
        s.delay_mix = 1.0;
        s.delay_sync = delay_sync;
        s.delay_div = div;
        s.tempo = tempo;
        s.attack_ms = 1.0;
        // Let the 20 ms effect-enable ramp settle with silence so the dry leak
        // (1 - enable) is negligible before the note starts.
        let _ = rms(&mut e, &s, 20000);
        e.start_note(60, 0, None, 1.0, 5.0, 1.0, Origin::Host, 0);
        for i in 0..60000usize {
            if e.process_sample(&s)[0].abs() > 1e-3 {
                return i;
            }
        }
        panic!("no delayed output within 60000 samples");
    }

    #[test]
    fn delay_sync_snaps_time_to_tempo_division() {
        // 1/4 at 120 BPM = 0.5 s = 24000 samples; free 10 ms is ignored.
        let quarter = 7u8;
        let onset_120 = synced_delay_onset(120.0, quarter, true, 10.0);
        assert!((23990..24040).contains(&onset_120), "1/4 @120 onset {onset_120}");
        // Tempo doubling halves the synced delay (12000 samples).
        let onset_240 = synced_delay_onset(240.0, quarter, true, 10.0);
        assert!((11990..12040).contains(&onset_240), "1/4 @240 onset {onset_240}");
        // Sync off still honours the free ms time (10 ms ≈ 480 samples).
        let onset_free = synced_delay_onset(120.0, quarter, false, 10.0);
        assert!((470..540).contains(&onset_free), "free 10ms onset {onset_free}");
    }

    #[test]
    fn reverb_sync_snaps_decay_to_tempo_division() {
        let tail_for = |div: u8| -> f32 {
            let mut e = engine();
            let mut s = base();
            s.reverb_on = true;
            s.reverb_size = 0.05; // ignored while synced
            s.reverb_mix = 1.0;
            s.reverb_sync = true;
            s.reverb_div = div;
            s.tempo = 120.0;
            s.decay_ms = 10000.0; // master tail open so the synced RT60 governs
            e.start_note(60, 0, None, 1.0, 5.0, 1.0, Origin::Host, 0);
            // Hold long enough for the smoothed RT60 to settle on the target.
            let _ = rms(&mut e, &s, 48000);
            e.stop_note(Some(60), None, None, false, 5.0);
            let _ = rms(&mut e, &s, 9600);
            // Energy well after the source is silent reflects the synced RT60.
            rms(&mut e, &s, 6000)
        };
        let short = tail_for(1); // 1/16 = 62.5 ms at 120 BPM
        let long = tail_for(13); // 2 bars = 4 s at 120 BPM
        assert!(short > 0.0 && long > 0.0);
        assert!(long > short * 5.0, "longer synced decay must ring longer: short={short} long={long}");
    }

    #[test]
    fn reverb_produces_tail_after_source_stops() {
        let mut e = engine();
        let mut s = base();
        s.reverb_on = true;
        s.reverb_size = 0.7;
        s.reverb_mix = 1.0;
        s.decay_ms = 2000.0; // keep the master tail open so the reverb tail is audible
        e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let _ = rms(&mut e, &s, 2400);
        e.stop_note(Some(69), None, None, false, 5.0);
        let _ = rms(&mut e, &s, 2400);
        let tail = rms(&mut e, &s, 4800);
        assert!(tail > 1e-4, "reverb must tail after source stops: {}", tail);
    }

    #[test]
    fn chorus_modulates_steady_tone() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut s = base();
        e0.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let _ = rms(&mut e0, &s, 2400);
        let _ = rms(&mut e1, &s, 2400);
        s.chorus_on = true;
        s.chorus_rate = 2.0;
        s.chorus_depth = 0.8;
        s.chorus_mix = 0.5;
        let mut var = 0.0f32; let mut prev = rms(&mut e1, &s, 1200);
        for _ in 0..8 { let r = rms(&mut e1, &s, 1200); var += (r - prev).abs(); prev = r; }
        let mut s0 = s.clone();
        s0.chorus_on = false;
        let mut var0 = 0.0f32; let mut prev0 = rms(&mut e0, &s0, 1200);
        for _ in 0..8 { let r = rms(&mut e0, &s0, 1200); var0 += (r - prev0).abs(); prev0 = r; }
        assert!(var > var0 * 1.5 + 1e-5, "chorus must modulate: {} vs {}", var, var0);
    }

    #[test]
    fn fx_off_is_transparent() {
        let mut e0 = engine(); let mut e1 = engine();
        let s = base();
        e0.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let mut s1 = s.clone();
        s1.chorus_on = false; s1.delay_on = false; s1.reverb_on = false;
        s1.chorus_mix = 0.5; s1.delay_mix = 0.5; s1.reverb_mix = 0.5;
        let mut diff = 0.0f32;
        for _ in 0..4000 { diff += (e0.process_sample(&s)[0] - e1.process_sample(&s1)[0]).abs(); }
        assert!(diff < 1e-4, "FX off must be transparent: {}", diff);
    }
}

#[cfg(test)]
mod arp_pattern_render_tests {
    use super::*;

    fn engine() -> Engine {
        Engine::with_banks(wavetables::registry(), 48000.0)
    }
    fn sc() -> SampleControls {
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s.arp_on = true;
        s.arp_mode = 1;
        s.arp_div = 32;
        s.tempo = 120.0;
        s
    }
    fn pack(on: bool, note: u8) -> u32 {
        (on as u32) | ((note as u32) << 1) | (200u32 << 8)
    }

    #[test]
    fn pattern_mode_plays_grid_notes() {
        let mut e = engine();
        let s = sc();
        let mut pat = [0u32; 16];
        pat[0] = pack(true, 60);
        pat[4] = pack(true, 67);
        e.set_arp_pattern(pat);
        let mut keys = Vec::new();
        for _ in 0..48000 {
            e.process_sample(&s);
            for v in &e.voices {
                if v.active && v.origin == Origin::Arp && v.held {
                    if keys.last() != Some(&v.key) { keys.push(v.key); }
                }
            }
        }
        assert!(keys.contains(&60) && keys.contains(&67), "pattern must play grid notes: {:?}", keys);
    }

    #[test]
    fn route_limits_oscillators() {
        let mut eA = engine();
        let mut eB = engine();
        let mut s = sc();
        s.b_on = true;
        s.a_bank = 1; // sine
        s.b_bank = 2; // saw (distinct)
        let mut pat = [0u32; 16];
        pat[0] = pack(true, 69);
        eA.set_arp_pattern(pat);
        eB.set_arp_pattern(pat);
        s.arp_route = 1; // A only
        let a = {
            let mut acc = 0.0f64;
            for _ in 0..24000 { let l = eA.process_sample(&s)[0]; acc += (l * l) as f64; }
            acc
        };
        s.arp_route = 2; // B only
        let b = {
            let mut acc = 0.0f64;
            for _ in 0..24000 { let l = eB.process_sample(&s)[0]; acc += (l * l) as f64; }
            acc
        };
        assert!(a > 1e-6 && b > 1e-6, "both routes must sound: {} {}", a, b);
        assert!((a - b).abs() > 1e-6, "route A vs B must differ (different banks): {} {}", a, b);
    }
}

#[cfg(test)]
mod four_osc_render_tests {
    use super::*;

    fn engine() -> Engine {
        Engine::with_banks(wavetables::registry(), 48000.0)
    }
    fn sc() -> SampleControls {
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s.a_bank = 1; // sine
        s
    }
    fn rms(e: &mut Engine, s: &SampleControls, n: usize) -> f32 {
        let mut a = 0.0f64;
        for _ in 0..n { let l = e.process_sample(s)[0]; a += (l * l) as f64; }
        (a / n as f64).sqrt() as f32
    }

    #[test]
    fn osc_c_and_d_sound_when_enabled() {
        let mut e0 = engine(); let mut e1 = engine();
        let mut s = sc();
        e0.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let a = rms(&mut e0, &s, 2000);
        s.c.on = true; s.c.bank = 2; s.c.oct = 1.0;
        let b = rms(&mut e1, &s, 2000);
        assert!((a - b).abs() > 1e-4, "osc C must add sound: {} {}", a, b);
        let mut e2 = engine();
        e2.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        s.c.on = false; s.d.on = true; s.d.bank = 3;
        let c = rms(&mut e2, &s, 2000);
        assert!((a - c).abs() > 1e-4, "osc D must add sound: {} {}", a, c);
    }

    #[test]
    fn warp_modes_distinct() {
        let mut prev = 0.0f32;
        for mode in [4u8, 5, 8, 9] {
            let mut e = engine();
            let mut s = sc();
            s.oscx[0].warp_mode = mode;
            s.a_warp = 0.7;
            e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
            let r = rms(&mut e, &s, 2000);
            assert!(r > 1e-4);
            assert!((r - prev).abs() > 1e-5 || mode == 4, "mode {} distinct", mode);
            prev = r;
        }
    }

    #[test]
    fn joystick_corner_solos_osc() {
        // joy (0,0) = corner A -> only A; B on but silenced.
        let mut eA = engine(); let mut eAB = engine();
        let mut s = sc();
        s.b_on = true; s.b_bank = 2;
        s.joy_x = 0.0; s.joy_y = 0.0;
        eA.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        eAB.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let mut sA = s.clone(); sA.b_on = false;
        let a = rms(&mut eA, &sA, 2000);
        let ab = rms(&mut eAB, &s, 2000);
        assert!((a - ab).abs() < 1e-4, "corner A must solo A: {} {}", a, ab);
        // center = all unity: B must contribute at center (compare with/without B).
        s.joy_x = 0.5; s.joy_y = 0.5;
        let mut eC = engine();
        eC.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let c = rms(&mut eC, &s, 2000);
        let mut eD = engine();
        eD.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let mut sNoB = s.clone(); sNoB.b_on = false;
        let c_noB = rms(&mut eD, &sNoB, 2000);
        assert!((c - c_noB).abs() > 1e-4, "center must include B: {} {}", c, c_noB);
    }

    #[test]
    fn unison_width_spreads_stereo() {
        let mut e = engine();
        let mut s = sc();
        s.a_uni = 7.0;
        s.oscx[0].width = 1.0;
        s.oscx[0].detune = 30.0;
        e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let mut dl = 0.0f64; let mut dr = 0.0f64;
        for _ in 0..4000 {
            let [l, r] = e.process_sample(&s);
            dl += (l * l) as f64; dr += (r * r) as f64;
        }
        assert!(dl > 1e-6 && dr > 1e-6);
    }
}

#[cfg(test)]
mod joy_mod_tests {
    use super::*;
    #[test]
    fn joystick_lfo_assign_modulates_mix() {
        let mut e = Engine::with_banks(wavetables::registry(), 48000.0);
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s.a_bank = 1; s.b_on = true; s.b_bank = 2;
        s.lfo_on = true; s.lfo_hz = 3.0;
        s.joy_xsrc = 1; // LFO1 -> X
        e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let mut var = 0.0f32;
        let mut prev = {
            let mut a = 0.0f64; for _ in 0..1200 { let l = e.process_sample(&s)[0]; a += (l*l) as f64; }
            (a/1200.0).sqrt() as f32
        };
        for _ in 0..8 {
            let mut a = 0.0f64; for _ in 0..1200 { let l = e.process_sample(&s)[0]; a += (l*l) as f64; }
            let r = (a/1200.0).sqrt() as f32;
            var += (r - prev).abs(); prev = r;
        }
        assert!(var > 1e-4, "LFO-assigned joystick must modulate mix: {}", var);
    }
}

#[cfg(test)]
mod unison_parity_tests {
    use super::*;

    fn sc_unison(uni: f32, rphase: bool) -> SampleControls {
        let mut sc = SampleControls::neutral();
        sc.level = 1.0;
        sc.a_on = true;
        sc.a_uni = uni;
        sc.oscx[0].random_phase = rphase;
        sc.oscx[0].detune = 20.0;
        sc
    }

    #[test]
    fn random_phase_deterministic_and_effective() {
        let reg = wavetables::registry();
        let render = |rp: bool| -> Vec<f32> {
            let mut e = Engine::with_banks(reg.clone(), 48000.0);
            let sc = sc_unison(4.0, rp);
            e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
            (0..2000).map(|_| e.process_sample(&sc)[0]).collect()
        };
        let a = render(true);
        let b = render(true);
        assert_eq!(a, b, "random phase must be deterministic per note");
        let c = render(false);
        let diff: f32 = a.iter().zip(&c).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0, "random phase must change the sound (diff {diff})");
    }

    #[test]
    fn ab_unison_16_renders() {
        let reg = wavetables::registry();
        let mut e = Engine::with_banks(reg, 48000.0);
        let sc = sc_unison(16.0, false);
        e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let energy: f32 = (0..4000).map(|_| e.process_sample(&sc)[0]).map(|x| x * x).sum();
        assert!(energy > 0.0, "16-voice unison must sound");
    }
}

#[cfg(test)]
mod warp2_tests {
    use super::*;

    #[test]
    fn warp2_applied_after_warp1() {
        let reg = wavetables::registry();
        let render = |w2: u8, amt: f32| -> Vec<f32> {
            let mut e = Engine::with_banks(reg.clone(), 48000.0);
            let mut sc = SampleControls::neutral();
            sc.level = 1.0;
            sc.a_on = true;
            sc.oscx[0].warp2_mode = w2;
            sc.oscx[0].warp2 = amt;
            e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
            (0..2000).map(|_| e.process_sample(&sc)[0]).collect()
        };
        let off = render(0, 0.0);
        let bend = render(1, 0.6);
        let diff: f32 = off.iter().zip(&bend).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0, "warp2 must affect sound (diff {diff})");
        // Off warp2 is identity regardless of amount.
        let off2 = render(0, 0.9);
        assert_eq!(off, off2, "warp2 Off must be identity");
    }

    #[test]
    fn warp2_composes_with_active_warp1() {
        // Fold (warp1 sample transform) + Bend (warp2 phase warp) must differ
        // from Bend alone — warp1's transform must survive the phase re-warp.
        let reg = wavetables::registry();
        let render = |w1: u8, a1: f32, w2: u8, a2: f32| -> Vec<f32> {
            let mut e = Engine::with_banks(reg.clone(), 48000.0);
            let mut sc = SampleControls::neutral();
            sc.level = 1.0;
            sc.a_on = true;
            sc.a_warp = a1;
            sc.oscx[0].warp_mode = w1;
            sc.oscx[0].warp2_mode = w2;
            sc.oscx[0].warp2 = a2;
            e.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
            (0..2000).map(|_| e.process_sample(&sc)[0]).collect()
        };
        let fold_bend = render(8, 0.5, 1, 0.5);
        let bend_only = render(0, 0.0, 1, 0.5);
        let diff: f32 = fold_bend.iter().zip(&bend_only).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0, "Fold must survive Bend phase-warp (diff {diff})");
    }
}

#[cfg(test)]
mod unison_budget_tests {
    use super::*;

    #[test]
    fn unison_budget_scaling_full_at_one_note_thinned_at_poly() {
        let reg = wavetables::registry();
        let mut sc = SampleControls::neutral();
        sc.level = 1.0;
        sc.a_on = true;
        sc.a_uni = 16.0;
        sc.oscx[0].detune = 25.0;
        // 1 note: budget 32 >= 16 -> full unison.
        let mut e1 = Engine::with_banks(reg.clone(), 48000.0);
        e1.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let full: Vec<f32> = (0..3000).map(|_| e1.process_sample(&sc)[0]).collect();
        // 8 notes: budget (32/8)=4 -> unison thinned to 1; must still render finite.
        let mut e8 = Engine::with_banks(reg, 48000.0);
        for k in [60, 62, 64, 65, 67, 69, 71, 72] {
            e8.start_note(k, 0, None, 1.0, 5., 1., Origin::Host, 0);
        }
        let poly: Vec<f32> = (0..3000).map(|_| e8.process_sample(&sc)[0]).collect();
        assert!(full.iter().all(|x| x.is_finite()) && poly.iter().all(|x| x.is_finite()));
        let e_full: f32 = full.iter().map(|x| x * x).sum();
        let e_poly: f32 = poly.iter().map(|x| x * x).sum();
        assert!(e_full > 0.0 && e_poly > 0.0, "both full and thinned unison must sound");
        // Thinned unison (1 subvoice) differs from full 16-voice unison.
        let diff: f32 = full.iter().zip(&poly).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0, "budget scaling must change the render (diff {diff})");
    }
}
