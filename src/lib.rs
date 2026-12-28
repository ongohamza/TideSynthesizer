mod dsp;
mod effects;
mod fx;
pub mod preset_store;
pub mod engine;
use engine::modmatrix::{ModDest, ModRouteSample, ModSource};
mod bank;
mod frames;
mod patch;
mod presets;
pub mod serum;
pub mod protected;
mod editor;
mod envelope;
mod filter;
mod modulation;
mod oscillator;
#[cfg(feature = "preview")]
pub use editor::render_preview;
use nice_plug::{editor::dpi::LogicalSize, prelude::*};
use nice_plug_iced::{
    IcedEditor, IcedEditorState, IcedNiceContext, IcedNiceSettings, PersistentState, application,
    create_iced_editor, iced::PollSubNotifier,
};
use std::sync::{Arc, Mutex};
use engine::telemetry::{Clock, Telemetry};
use engine::Origin;

#[cfg(feature = "standalone")]
mod audio_settings;
#[cfg(all(test, feature = "standalone"))]
mod audio_settings_tests;
use filter::FilterMode;
use modulation::LfoShape;

/// Non-param patch state persisted via `#[persist]`. Couples the document with
/// the engine's RenderPatch slot so a preset load / state restore rebuilds
/// the immutable snapshot off-RT. The Mutex is touched ONLY off-RT (GUI/state);
/// the audio path reads the slot lock-free, never the Mutex.
pub struct PatchState {
    doc: Mutex<patch::PatchDoc>,
    render: Arc<engine::render_patch::PatchSlot>,
    /// P7: the engine's FX rack (shared). Rebuilt off-RT on set_doc so the
    /// production preset-load / state-restore path consumes the rack config.
    fx_rack_slot: Mutex<Option<Arc<Mutex<fx::FxRack>>>>,
}
impl Default for PatchState {
    fn default() -> Self {
        let doc = patch::PatchDoc::default();
        let render = Arc::new(engine::render_patch::PatchSlot::new(
            engine::render_patch::RenderPatch::from_doc(&doc),
        ));
        Self { doc: Mutex::new(doc), render, fx_rack_slot: Mutex::new(None) }
    }
}
impl PatchState {
    pub fn render_handle(&self) -> Arc<engine::render_patch::PatchSlot> {
        self.render.clone()
    }
    /// P7: bind the engine's shared FX rack (off-RT, at plugin init).
    pub fn bind_fx_rack(&self, rack: Arc<Mutex<fx::FxRack>>) {
        *self.fx_rack_slot.lock().unwrap() = Some(rack);
    }
    pub fn doc(&self) -> patch::PatchDoc {
        self.doc.lock().unwrap().clone()
    }
    /// Off-RT: sanitize, then rebuild + swap the RenderPatch and store the
    /// document under one lock so doc↔render can never desync under concurrent
    /// GUI preset load + host state restore.
    pub fn set_doc(&self, mut doc: patch::PatchDoc) {
        doc.sanitize();
        let mut g = self.doc.lock().unwrap();
        self.render.store(engine::render_patch::RenderPatch::from_doc(&doc));
        // P7: rebuild the engine FX rack from the production patch path.
        if let Some(rack) = self.fx_rack_slot.lock().unwrap().clone() {
            if let Ok(mut r) = rack.lock() {
                *r = fx::FxRack::from_configs(&doc.modules.fx_rack);
            }
        }
        *g = doc;
    }
}
impl<'a> nice_plug::params::persist::PersistentField<'a, patch::PatchDoc> for PatchState {
    fn set(&self, new_value: patch::PatchDoc) {
        self.set_doc(new_value);
    }
    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&patch::PatchDoc) -> R,
    {
        f(&self.doc.lock().unwrap())
    }
}

/// Resolve the effective tempo: host transport when present (>0), else the
/// patch fallback. Used for both the engine sync and the clock telemetry so the
/// displayed tempo always matches the audible sync rate.
fn resolve_tempo(transport: f32, fallback: f32) -> f32 {
    if transport > 0.0 { transport } else { fallback }
}

#[derive(Params)]
struct Controls {
    #[id = "shape"]
    shape: FloatParam,
    #[id = "attack"]
    attack: FloatParam,
    #[id = "release"]
    release: FloatParam,
    #[id = "tone"]
    tone: FloatParam,
    #[id = "level"]
    level: FloatParam,
    // Envelope (ENV 1)
    #[id = "env_decay"]
    env_decay: FloatParam,
    #[id = "env_sustain"]
    env_sustain: FloatParam,
    // Filter (FILTER 1)
    #[id = "filter_mode"]
    filter_mode: EnumParam<FilterMode>,
    #[id = "filter_resonance"]
    filter_resonance: FloatParam,
    #[id = "filter_drive"]
    filter_drive: FloatParam,
    #[id = "filter_mix"]
    filter_mix: FloatParam,
    // LFO 1
    #[id = "lfo_on"]
    lfo_on: BoolParam,
    #[id = "lfo_shape"]
    lfo_shape: EnumParam<LfoShape>,
    #[id = "lfo_hz"]
    lfo_hz: FloatParam,
    #[id = "lfo_phase"]
    lfo_phase: FloatParam,
    #[id = "lfo_smooth"]
    lfo_smooth: FloatParam,
    #[id = "lfo_sync"]
    lfo_sync: BoolParam,
    #[id = "lfo_div"]
    lfo_div: IntParam,
    #[id = "chorus_on"]
    chorus_on: BoolParam,
    #[id = "chorus_rate"]
    chorus_rate: FloatParam,
    #[id = "chorus_depth"]
    chorus_depth: FloatParam,
    #[id = "chorus_mix"]
    chorus_mix: FloatParam,
    #[id = "delay_on"]
    delay_on: BoolParam,
    #[id = "delay_time"]
    delay_time: FloatParam,
    #[id = "delay_feedback"]
    delay_feedback: FloatParam,
    #[id = "delay_mix"]
    delay_mix: FloatParam,
    #[id = "reverb_on"]
    reverb_on: BoolParam,
    #[id = "reverb_size"]
    reverb_size: FloatParam,
    #[id = "reverb_damp"]
    reverb_damp: FloatParam,
    #[id = "reverb_mix"]
    reverb_mix: FloatParam,
    #[id = "macro_motion"]
    macro_motion: FloatParam,
    #[id = "macro_tone"]
    macro_tone: FloatParam,
    #[id = "macro_space"]
    macro_space: FloatParam,
    #[id = "macro_texture"]
    macro_texture: FloatParam,
    #[id = "macro5"]
    macro5: FloatParam,
    #[id = "macro6"]
    macro6: FloatParam,
    #[id = "macro7"]
    macro7: FloatParam,
    #[id = "macro8"]
    macro8: FloatParam,
    #[id = "pitch_range"]
    pitch_range: IntParam,
    #[id = "arp_on"]
    arp_on: BoolParam,
    #[id = "arp_dir"]
    arp_dir: IntParam,
    #[id = "arp_div"]
    arp_div: IntParam,
    #[id = "arp_oct"]
    arp_oct: IntParam,
    #[id = "arp_gate"]
    arp_gate: FloatParam,
    #[id = "filter_on"]
    filter_on: BoolParam,
    #[id = "env_on"]
    env_on: BoolParam,
    #[id = "a_bank"]
    a_bank: IntParam,
    #[id = "b_bank"]
    b_bank: IntParam,
    #[id = "c_on"]
    c_on: BoolParam,
    #[id = "c_oct"]
    c_oct: IntParam,
    #[id = "c_semi"]
    c_semi: IntParam,
    #[id = "c_fine"]
    c_fine: FloatParam,
    #[id = "c_bank"]
    c_bank: IntParam,
    #[id = "c_pos"]
    c_pos: FloatParam,
    #[id = "c_warp"]
    c_warp: FloatParam,
    #[id = "c_uni"]
    c_uni: IntParam,
    #[id = "c_gain"]
    c_gain: FloatParam,
    #[id = "c_type"]
    c_type: IntParam,
    #[id = "c_shape"]
    c_shape: IntParam,
    #[id = "d_on"]
    d_on: BoolParam,
    #[id = "d_oct"]
    d_oct: IntParam,
    #[id = "d_semi"]
    d_semi: IntParam,
    #[id = "d_fine"]
    d_fine: FloatParam,
    #[id = "d_bank"]
    d_bank: IntParam,
    #[id = "d_pos"]
    d_pos: FloatParam,
    #[id = "d_warp"]
    d_warp: FloatParam,
    #[id = "d_uni"]
    d_uni: IntParam,
    #[id = "d_gain"]
    d_gain: FloatParam,
    #[id = "d_type"]
    d_type: IntParam,
    #[id = "d_shape"]
    d_shape: IntParam,
    #[id = "a_wmode"]
    a_wmode: IntParam,
    #[id = "a_wmode2"]
    a_wmode2: IntParam,
    #[id = "a_warp2"]
    a_warp2: FloatParam,
    #[id = "a_umode"]
    a_umode: IntParam,
    #[id = "a_stack"]
    a_stack: IntParam,
    #[id = "a_width"]
    a_width: FloatParam,
    #[id = "a_detune"]
    a_detune: FloatParam,
    #[id = "a_blend"]
    a_blend: FloatParam,
    #[id = "a_phase"]
    a_phase: FloatParam,
    #[id = "a_pan"]
    a_pan: FloatParam,
    #[id = "a_rphase"]
    a_rphase: BoolParam,
    #[id = "b_wmode"]
    b_wmode: IntParam,
    #[id = "b_wmode2"]
    b_wmode2: IntParam,
    #[id = "b_warp2"]
    b_warp2: FloatParam,
    #[id = "b_umode"]
    b_umode: IntParam,
    #[id = "b_stack"]
    b_stack: IntParam,
    #[id = "b_width"]
    b_width: FloatParam,
    #[id = "b_detune"]
    b_detune: FloatParam,
    #[id = "b_blend"]
    b_blend: FloatParam,
    #[id = "b_phase"]
    b_phase: FloatParam,
    #[id = "b_pan"]
    b_pan: FloatParam,
    #[id = "b_rphase"]
    b_rphase: BoolParam,
    #[id = "c_wmode"]
    c_wmode: IntParam,
    #[id = "c_wmode2"]
    c_wmode2: IntParam,
    #[id = "c_warp2"]
    c_warp2: FloatParam,
    #[id = "c_umode"]
    c_umode: IntParam,
    #[id = "c_stack"]
    c_stack: IntParam,
    #[id = "c_width"]
    c_width: FloatParam,
    #[id = "c_detune"]
    c_detune: FloatParam,
    #[id = "c_blend"]
    c_blend: FloatParam,
    #[id = "c_phase"]
    c_phase: FloatParam,
    #[id = "c_pan"]
    c_pan: FloatParam,
    #[id = "c_rphase"]
    c_rphase: BoolParam,
    #[id = "d_wmode"]
    d_wmode: IntParam,
    #[id = "d_wmode2"]
    d_wmode2: IntParam,
    #[id = "d_warp2"]
    d_warp2: FloatParam,
    #[id = "d_umode"]
    d_umode: IntParam,
    #[id = "d_stack"]
    d_stack: IntParam,
    #[id = "d_width"]
    d_width: FloatParam,
    #[id = "d_detune"]
    d_detune: FloatParam,
    #[id = "d_blend"]
    d_blend: FloatParam,
    #[id = "d_phase"]
    d_phase: FloatParam,
    #[id = "d_pan"]
    d_pan: FloatParam,
    #[id = "d_rphase"]
    d_rphase: BoolParam,
    #[id = "joy_x"]
    joy_x: FloatParam,
    #[id = "joy_y"]
    joy_y: FloatParam,
    #[id = "joy_xsrc"]
    joy_xsrc: IntParam,
    #[id = "joy_ysrc"]
    joy_ysrc: IntParam,
    #[id = "arp_mode"]
    arp_mode: IntParam,
    #[id = "arp_route"]
    arp_route: IntParam,
    #[id = "arp_swing"]
    arp_swing: FloatParam,
    #[id = "arp_latch"]
    arp_latch: BoolParam,
    #[id = "mod_en_0"]
    mod_en_0: BoolParam,
    #[id = "mod_src_0"]
    mod_src_0: EnumParam<ModSource>,
    #[id = "mod_dst_0"]
    mod_dst_0: EnumParam<ModDest>,
    #[id = "mod_depth_0"]
    mod_depth_0: FloatParam,
    #[id = "mod_en_1"]
    mod_en_1: BoolParam,
    #[id = "mod_src_1"]
    mod_src_1: EnumParam<ModSource>,
    #[id = "mod_dst_1"]
    mod_dst_1: EnumParam<ModDest>,
    #[id = "mod_depth_1"]
    mod_depth_1: FloatParam,
    #[id = "mod_en_2"]
    mod_en_2: BoolParam,
    #[id = "mod_src_2"]
    mod_src_2: EnumParam<ModSource>,
    #[id = "mod_dst_2"]
    mod_dst_2: EnumParam<ModDest>,
    #[id = "mod_depth_2"]
    mod_depth_2: FloatParam,
    #[id = "mod_en_3"]
    mod_en_3: BoolParam,
    #[id = "mod_src_3"]
    mod_src_3: EnumParam<ModSource>,
    #[id = "mod_dst_3"]
    mod_dst_3: EnumParam<ModDest>,
    #[id = "mod_depth_3"]
    mod_depth_3: FloatParam,
    #[id = "mod_en_4"]
    mod_en_4: BoolParam,
    #[id = "mod_src_4"]
    mod_src_4: EnumParam<ModSource>,
    #[id = "mod_dst_4"]
    mod_dst_4: EnumParam<ModDest>,
    #[id = "mod_depth_4"]
    mod_depth_4: FloatParam,
    #[id = "mod_en_5"]
    mod_en_5: BoolParam,
    #[id = "mod_src_5"]
    mod_src_5: EnumParam<ModSource>,
    #[id = "mod_dst_5"]
    mod_dst_5: EnumParam<ModDest>,
    #[id = "mod_depth_5"]
    mod_depth_5: FloatParam,
    #[id = "mod_en_6"]
    mod_en_6: BoolParam,
    #[id = "mod_src_6"]
    mod_src_6: EnumParam<ModSource>,
    #[id = "mod_dst_6"]
    mod_dst_6: EnumParam<ModDest>,
    #[id = "mod_depth_6"]
    mod_depth_6: FloatParam,
    #[id = "mod_en_7"]
    mod_en_7: BoolParam,
    #[id = "mod_src_7"]
    mod_src_7: EnumParam<ModSource>,
    #[id = "mod_dst_7"]
    mod_dst_7: EnumParam<ModDest>,
    #[id = "mod_depth_7"]
    mod_depth_7: FloatParam,

    // Oscillator A
    #[id = "a_on"]
    a_on: BoolParam,
    #[id = "a_oct"]
    a_oct: IntParam,
    #[id = "a_semi"]
    a_semi: IntParam,
    #[id = "a_fine"]
    a_fine: FloatParam,
    #[id = "a_warp"]
    a_warp: FloatParam,
    #[id = "a_uni"]
    a_uni: IntParam,
    #[id = "a_gain"]
    a_gain: FloatParam,
    // Oscillator B
    #[id = "b_on"]
    b_on: BoolParam,
    #[id = "b_oct"]
    b_oct: IntParam,
    #[id = "b_semi"]
    b_semi: IntParam,
    #[id = "b_fine"]
    b_fine: FloatParam,
    #[id = "b_warp"]
    b_warp: FloatParam,
    #[id = "b_uni"]
    b_uni: IntParam,
    #[id = "b_gain"]
    b_gain: FloatParam,
    // Tempo sync for the built-in delay/reverb (appended: existing param
    // indices/IDs above stay untouched for host automation compatibility).
    #[id = "delay_sync"]
    delay_sync: BoolParam,
    #[id = "delay_div"]
    delay_div: IntParam,
    #[id = "reverb_sync"]
    reverb_sync: BoolParam,
    #[id = "reverb_div"]
    reverb_div: IntParam,
    /// Persisted non-param patch state (LFO curve, bank, tempo, content, modules).
    #[persist = "tide_patch"]
    pub patch_state: PatchState,
}
impl Controls {
    fn mod_en(&self, i: usize) -> bool {
        match i { 0=>self.mod_en_0.value(),1=>self.mod_en_1.value(),2=>self.mod_en_2.value(),3=>self.mod_en_3.value(),4=>self.mod_en_4.value(),5=>self.mod_en_5.value(),6=>self.mod_en_6.value(),_=>self.mod_en_7.value() }
    }
    fn mod_src(&self, i: usize) -> u8 {
        let v = match i { 0=>self.mod_src_0.value(),1=>self.mod_src_1.value(),2=>self.mod_src_2.value(),3=>self.mod_src_3.value(),4=>self.mod_src_4.value(),5=>self.mod_src_5.value(),6=>self.mod_src_6.value(),_=>self.mod_src_7.value() };
        v as u8
    }
    fn mod_dst(&self, i: usize) -> u8 {
        let v = match i { 0=>self.mod_dst_0.value(),1=>self.mod_dst_1.value(),2=>self.mod_dst_2.value(),3=>self.mod_dst_3.value(),4=>self.mod_dst_4.value(),5=>self.mod_dst_5.value(),6=>self.mod_dst_6.value(),_=>self.mod_dst_7.value() };
        v as u8
    }
    fn mod_depth(&self, i: usize) -> f32 {
        match i { 0=>self.mod_depth_0.value(),1=>self.mod_depth_1.value(),2=>self.mod_depth_2.value(),3=>self.mod_depth_3.value(),4=>self.mod_depth_4.value(),5=>self.mod_depth_5.value(),6=>self.mod_depth_6.value(),_=>self.mod_depth_7.value() }
    }
    fn ordered(&self) -> [&FloatParam; 5] {
        [
            &self.shape,
            &self.attack,
            &self.release,
            &self.tone,
            &self.level,
        ]
    }
}
impl Default for Controls {
    fn default() -> Self {
        fn param(name: &str, value: f32, min: f32, max: f32, unit: &'static str) -> FloatParam {
            // Fixed 6-decimal text conversion absorbs f32 normalized<->plain ULP
            // noise so value/string roundtrips are consistent (clap-validator
            // param-conversions). The engine clamps physical domains separately.
            FloatParam::new(name, value, FloatRange::Linear { min, max })
                .with_unit(unit)
                .with_smoother(SmoothingStyle::Linear(10.0))
                .with_value_to_string(std::sync::Arc::new(|v: f32| {
                    // ~5 significant figures (magnitude-adaptive decimals): resolution
                    // ~v*1e-5 sits well above f32 normalized<->plain roundtrip noise
                    // (~few ULP) for every range, so value/string roundtrips are stable.
                    if v == 0.0 || !v.is_finite() {
                        return format!("{:.5}", v);
                    }
                    let mag = v.abs().log10().floor() as i32;
                    let decimals = (4 - mag).clamp(0, 8) as usize;
                    format!("{:.*}", decimals, v)
                }))
                .with_string_to_value(std::sync::Arc::new(|s: &str| {
                    let t: String = s.trim().chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+' || *c == 'e' || *c == 'E')
                        .collect();
                    t.parse::<f32>().ok()
                }))
        }
        // Note-division int param with musical text readout ("1/8D", "1/4T", ...).
        fn sync_div_param(name: &str, default: i32, max: i32) -> IntParam {
            IntParam::new(name, default, IntRange::Linear { min: 0, max })
                .with_value_to_string(std::sync::Arc::new(|v: i32| {
                    crate::modulation::sync_division_label(v).to_string()
                }))
                .with_string_to_value(std::sync::Arc::new(|s: &str| {
                    crate::modulation::sync_division_from_label(s)
                }))
        }
        Self {
            shape: param("Wavetable position", 0.5, 0., 1., ""),
            attack: param("Attack", 12., 1., 500., " ms"),
            release: param("Release", 180., 5., 1500., " ms"),
            tone: param("Low-pass cutoff", 6000., 80., 18000., " Hz"),
            level: param("Master level", 0.6, 0., 1., ""),
            // Envelope (ENV 1)
            env_decay: param("Decay", 0., 0., 2000., " ms"),
            env_sustain: param("Sustain", 1., 0., 1., ""),
            // Filter (FILTER 1)
            filter_mode: EnumParam::new("Filter mode", FilterMode::LegacyLP6),
            filter_resonance: param("Filter resonance", 0., 0., 1., ""),
            filter_drive: param("Filter drive", 0., 0., 24., " dB"),
            filter_mix: param("Filter mix", 1., 0., 1., ""),
            // LFO 1
            lfo_on: BoolParam::new("LFO on", false),
            lfo_shape: EnumParam::new("LFO shape", LfoShape::Sine),
            lfo_hz: param("LFO rate", 1., 0.01, 20., " Hz"),
            lfo_phase: param("LFO phase", 0., 0., 360., " deg"),
            lfo_smooth: param("LFO smooth", 0., 0., 1., ""),
            lfo_sync: BoolParam::new("LFO sync", false),
            lfo_div: IntParam::new("LFO division", 3, IntRange::Linear { min: 0, max: 6 }),
            chorus_on: BoolParam::new("Chorus on", false),
            chorus_rate: param("Chorus rate", 0.5, 0.05, 5., " Hz"),
            chorus_depth: param("Chorus depth", 0.5, 0., 1., ""),
            chorus_mix: param("Chorus mix", 0.5, 0., 1., ""),
            delay_on: BoolParam::new("Delay on", false),
            delay_time: param("Delay time", 375., 1., 2000., " ms"),
            delay_feedback: param("Delay feedback", 0.4, 0., 0.95, ""),
            delay_mix: param("Delay mix", 0.3, 0., 1., ""),
            reverb_on: BoolParam::new("Reverb on", false),
            reverb_size: param("Reverb size", 0.5, 0., 1., ""),
            reverb_damp: param("Reverb damp", 0.5, 0., 1., ""),
            reverb_mix: param("Reverb mix", 0.3, 0., 1., ""),
            macro_motion: param("Macro motion", 0., 0., 1., ""),
            macro_tone: param("Macro tone", 0., 0., 1., ""),
            macro_space: param("Macro space", 0., 0., 1., ""),
            macro_texture: param("Macro texture", 0., 0., 1., ""),
            macro5: param("Macro 5", 0., 0., 1., ""),
            macro6: param("Macro 6", 0., 0., 1., ""),
            macro7: param("Macro 7", 0., 0., 1., ""),
            macro8: param("Macro 8", 0., 0., 1., ""),
            pitch_range: IntParam::new("Pitch bend range", 2, IntRange::Linear { min: 1, max: 24 }),
            arp_on: BoolParam::new("Arp on", false),
            arp_dir: IntParam::new("Arp direction", 0, IntRange::Linear { min: 0, max: 3 }),
            arp_div: IntParam::new("Arp division", 1, IntRange::Linear { min: 0, max: 3 }),
            arp_oct: IntParam::new("Arp octaves", 1, IntRange::Linear { min: 1, max: 3 }),
            arp_gate: param("Arp gate", 0.5, 0., 0.95, ""),
            filter_on: BoolParam::new("Filter on", true),
            env_on: BoolParam::new("Env on", true),
            a_bank: IntParam::new("Osc A bank", 0, IntRange::Linear { min: 0, max: 255 }),
            b_bank: IntParam::new("Osc B bank", 0, IntRange::Linear { min: 0, max: 255 }),
            c_on: BoolParam::new("Osc C on", false),
            c_oct: IntParam::new("Osc C oct", 0, IntRange::Linear { min: -2, max: 2 }),
            c_semi: IntParam::new("Osc C semi", 0, IntRange::Linear { min: -12, max: 12 }),
            c_fine: param("Osc C fine", 0.0, -100.0, 100.0, " cents"),
            c_bank: IntParam::new("Osc C bank", 0, IntRange::Linear { min: 0, max: 255 }),
            c_pos: param("Osc C pos", 0.5, 0.0, 1.0, ""),
            c_warp: param("Osc C warp", 0.0, 0.0, 1.0, ""),
            c_uni: IntParam::new("Osc C uni", 1, IntRange::Linear { min: 1, max: 16 }),
            c_gain: param("Osc C gain", 1.0, 0.0, 1.0, ""),
            c_type: IntParam::new("Osc C type", 0, IntRange::Linear { min: 0, max: 2 }),
            c_shape: IntParam::new("Osc C shape", 0, IntRange::Linear { min: 0, max: 4 }),
            d_on: BoolParam::new("Osc D on", false),
            d_oct: IntParam::new("Osc D oct", 0, IntRange::Linear { min: -2, max: 2 }),
            d_semi: IntParam::new("Osc D semi", 0, IntRange::Linear { min: -12, max: 12 }),
            d_fine: param("Osc D fine", 0.0, -100.0, 100.0, " cents"),
            d_bank: IntParam::new("Osc D bank", 0, IntRange::Linear { min: 0, max: 255 }),
            d_pos: param("Osc D pos", 0.5, 0.0, 1.0, ""),
            d_warp: param("Osc D warp", 0.0, 0.0, 1.0, ""),
            d_uni: IntParam::new("Osc D uni", 1, IntRange::Linear { min: 1, max: 16 }),
            d_gain: param("Osc D gain", 1.0, 0.0, 1.0, ""),
            d_type: IntParam::new("Osc D type", 0, IntRange::Linear { min: 0, max: 2 }),
            d_shape: IntParam::new("Osc D shape", 0, IntRange::Linear { min: 0, max: 4 }),
            a_wmode: IntParam::new("Osc A wmode", 1, IntRange::Linear { min: 0, max: 12 }),
            a_wmode2: IntParam::new("Osc A wmode2", 0, IntRange::Linear { min: 0, max: 12 }),
            a_warp2: param("Osc A warp2", 0.0, 0.0, 1.0, ""),
            a_umode: IntParam::new("Osc A umode", 0, IntRange::Linear { min: 0, max: 4 }),
            a_stack: IntParam::new("Osc A stack", 0, IntRange::Linear { min: 0, max: 4 }),
            a_width: param("Osc A width", 0.8, 0.0, 1.0, ""),
            a_detune: param("Osc A detune", 7.0, 0.0, 100.0, ""),
            a_blend: param("Osc A blend", 0.75, 0.0, 1.0, ""),
            a_phase: param("Osc A phase", 0.0, 0.0, 1.0, ""),
            a_pan: param("Osc A pan", 0.0, -1.0, 1.0, ""),
            a_rphase: BoolParam::new("Osc A random phase", false),
            b_wmode: IntParam::new("Osc B wmode", 1, IntRange::Linear { min: 0, max: 12 }),
            b_wmode2: IntParam::new("Osc B wmode2", 0, IntRange::Linear { min: 0, max: 12 }),
            b_warp2: param("Osc B warp2", 0.0, 0.0, 1.0, ""),
            b_umode: IntParam::new("Osc B umode", 0, IntRange::Linear { min: 0, max: 4 }),
            b_stack: IntParam::new("Osc B stack", 0, IntRange::Linear { min: 0, max: 4 }),
            b_width: param("Osc B width", 0.8, 0.0, 1.0, ""),
            b_detune: param("Osc B detune", 7.0, 0.0, 100.0, ""),
            b_blend: param("Osc B blend", 0.75, 0.0, 1.0, ""),
            b_phase: param("Osc B phase", 0.0, 0.0, 1.0, ""),
            b_pan: param("Osc B pan", 0.0, -1.0, 1.0, ""),
            b_rphase: BoolParam::new("Osc B random phase", false),
            c_wmode: IntParam::new("Osc C wmode", 0, IntRange::Linear { min: 0, max: 12 }),
            c_wmode2: IntParam::new("Osc C wmode2", 0, IntRange::Linear { min: 0, max: 12 }),
            c_warp2: param("Osc C warp2", 0.0, 0.0, 1.0, ""),
            c_umode: IntParam::new("Osc C umode", 0, IntRange::Linear { min: 0, max: 4 }),
            c_stack: IntParam::new("Osc C stack", 0, IntRange::Linear { min: 0, max: 4 }),
            c_width: param("Osc C width", 0.8, 0.0, 1.0, ""),
            c_detune: param("Osc C detune", 7.0, 0.0, 100.0, ""),
            c_blend: param("Osc C blend", 0.75, 0.0, 1.0, ""),
            c_phase: param("Osc C phase", 0.0, 0.0, 1.0, ""),
            c_pan: param("Osc C pan", 0.0, -1.0, 1.0, ""),
            c_rphase: BoolParam::new("Osc C random phase", false),
            d_wmode: IntParam::new("Osc D wmode", 0, IntRange::Linear { min: 0, max: 12 }),
            d_wmode2: IntParam::new("Osc D wmode2", 0, IntRange::Linear { min: 0, max: 12 }),
            d_warp2: param("Osc D warp2", 0.0, 0.0, 1.0, ""),
            d_umode: IntParam::new("Osc D umode", 0, IntRange::Linear { min: 0, max: 4 }),
            d_stack: IntParam::new("Osc D stack", 0, IntRange::Linear { min: 0, max: 4 }),
            d_width: param("Osc D width", 0.8, 0.0, 1.0, ""),
            d_detune: param("Osc D detune", 7.0, 0.0, 100.0, ""),
            d_blend: param("Osc D blend", 0.75, 0.0, 1.0, ""),
            d_phase: param("Osc D phase", 0.0, 0.0, 1.0, ""),
            d_pan: param("Osc D pan", 0.0, -1.0, 1.0, ""),
            d_rphase: BoolParam::new("Osc D random phase", false),
            joy_x: param("Joystick X", 0.5, 0., 1., ""),
            joy_y: param("Joystick Y", 0.5, 0., 1., ""),
            joy_xsrc: IntParam::new("Joystick X source", 0, IntRange::Linear { min: 0, max: 6 }),
            joy_ysrc: IntParam::new("Joystick Y source", 0, IntRange::Linear { min: 0, max: 6 }),
            arp_mode: IntParam::new("Arp mode", 0, IntRange::Linear { min: 0, max: 1 }),
            arp_route: IntParam::new("Arp route", 0, IntRange::Linear { min: 0, max: 4 }),
            arp_swing: param("Arp swing", 0.0, 0.0, 0.5, ""),
            arp_latch: BoolParam::new("Arp latch", false),
            mod_en_0: BoolParam::new("Mod 0 enable", false),
            mod_src_0: EnumParam::new("Mod 0 source", ModSource::Lfo1),
            mod_dst_0: EnumParam::new("Mod 0 dest", ModDest::Cutoff),
            mod_depth_0: param("Mod 0 depth", 0., -1., 1., ""),
            mod_en_1: BoolParam::new("Mod 1 enable", false),
            mod_src_1: EnumParam::new("Mod 1 source", ModSource::Lfo1),
            mod_dst_1: EnumParam::new("Mod 1 dest", ModDest::Cutoff),
            mod_depth_1: param("Mod 1 depth", 0., -1., 1., ""),
            mod_en_2: BoolParam::new("Mod 2 enable", false),
            mod_src_2: EnumParam::new("Mod 2 source", ModSource::Lfo1),
            mod_dst_2: EnumParam::new("Mod 2 dest", ModDest::Cutoff),
            mod_depth_2: param("Mod 2 depth", 0., -1., 1., ""),
            mod_en_3: BoolParam::new("Mod 3 enable", false),
            mod_src_3: EnumParam::new("Mod 3 source", ModSource::Lfo1),
            mod_dst_3: EnumParam::new("Mod 3 dest", ModDest::Cutoff),
            mod_depth_3: param("Mod 3 depth", 0., -1., 1., ""),
            mod_en_4: BoolParam::new("Mod 4 enable", false),
            mod_src_4: EnumParam::new("Mod 4 source", ModSource::Lfo1),
            mod_dst_4: EnumParam::new("Mod 4 dest", ModDest::Cutoff),
            mod_depth_4: param("Mod 4 depth", 0., -1., 1., ""),
            mod_en_5: BoolParam::new("Mod 5 enable", false),
            mod_src_5: EnumParam::new("Mod 5 source", ModSource::Lfo1),
            mod_dst_5: EnumParam::new("Mod 5 dest", ModDest::Cutoff),
            mod_depth_5: param("Mod 5 depth", 0., -1., 1., ""),
            mod_en_6: BoolParam::new("Mod 6 enable", false),
            mod_src_6: EnumParam::new("Mod 6 source", ModSource::Lfo1),
            mod_dst_6: EnumParam::new("Mod 6 dest", ModDest::Cutoff),
            mod_depth_6: param("Mod 6 depth", 0., -1., 1., ""),
            mod_en_7: BoolParam::new("Mod 7 enable", false),
            mod_src_7: EnumParam::new("Mod 7 source", ModSource::Lfo1),
            mod_dst_7: EnumParam::new("Mod 7 dest", ModDest::Cutoff),
            mod_depth_7: param("Mod 7 depth", 0., -1., 1., ""),

            // Oscillator A
            a_on: BoolParam::new("Osc A on", true),
            a_oct: IntParam::new("Osc A octave", 0, IntRange::Linear { min: -2, max: 2 }),
            a_semi: IntParam::new("Osc A semitone", 0, IntRange::Linear { min: -12, max: 12 }),
            a_fine: param("Osc A fine", 0., -100., 100., " cents"),
            a_warp: param("Osc A warp", 0., 0., 1., ""),
            a_uni: IntParam::new("Osc A unison", 1, IntRange::Linear { min: 1, max: 16 }),
            a_gain: param("Osc A gain", 1., 0., 1., ""),
            // Oscillator B
            b_on: BoolParam::new("Osc B on", false),
            b_oct: IntParam::new("Osc B octave", 0, IntRange::Linear { min: -2, max: 2 }),
            b_semi: IntParam::new("Osc B semitone", 0, IntRange::Linear { min: -12, max: 12 }),
            b_fine: param("Osc B fine", 0., -100., 100., " cents"),
            b_warp: param("Osc B warp", 0., 0., 1., ""),
            b_uni: IntParam::new("Osc B unison", 1, IntRange::Linear { min: 1, max: 16 }),
            b_gain: param("Osc B gain", 1., 0., 1., ""),
            delay_sync: BoolParam::new("Delay tempo sync", false),
            delay_div: sync_div_param("Delay division", 4, crate::modulation::DELAY_DIV_COUNT - 1),
            reverb_sync: BoolParam::new("Reverb tempo sync", false),
            reverb_div: sync_div_param("Reverb division", 10, crate::modulation::REVERB_DIV_COUNT - 1),
            patch_state: PatchState::default(),
        }
    }
}

const N: usize = 2048;
pub struct Tide {
    controls: Arc<Controls>,
    editor: Arc<IcedEditorState>,
    notifier: PollSubNotifier,
    tables: Arc<[[f32; N]]>,
    engine: engine::Engine,
    telemetry: Arc<Telemetry>,
    last_ui_gen: u64,
    /// Bounded keyboard lane consumer (audio side). The producer lives in
    /// `note_producer_slot`, shared with the editor Panel.
    note_consumer: Option<editor::visual::notes::NoteConsumer>,
    /// Bounded keyboard lane producer slot (GUI side), shared with the Panel.
    note_producer_slot: Arc<Mutex<editor::visual::notes::NoteProducer>>,
    /// Shared UI-origin cancellation state (generation + acknowledgement).
    note_cancel: Arc<editor::visual::notes::CancelState>,
    /// Output observer tap (processing side).
    pcm_tap: Option<editor::visual::observer::PcmTap>,
    /// Analysis worker handle (joins outside the callback).
    worker: Option<AnalysisWorker>,
    /// Snapshot queue shared with the editor UI (UI consumes, never waits).
    snapshots: Arc<editor::visual::analysis::SnapshotQueue>,
    /// Engine sample-rate epoch shared with the analysis worker and the editor
    /// (observed values). Bumped by `activate` when a device restart changes
    /// the rate; the worker resets its analyzer on change.
    pub(crate) clock: Arc<Clock>,
    /// Engine mode (Fast default) + latency reporting state (Prompt 20).
    pub mode_state: protected::mode::ModeState,
    last_latency: u32,
    /// Compensating L delay when Protected renders via the in-process core
    /// (offline-safe path); matches the declared D+L latency. None for Fast.
    mode_delay: Option<protected::mode::OfflineCompensation>,
    /// Host processing mode observed at activation (Realtime/Buffered/Offline).
    pub process_mode: ProcessMode,
    /// GUI -> engine transient wheel input (shared with the editor Panel).
    perf: Arc<engine::telemetry::PerfInput>,
}

impl Drop for Tide {
    /// Final teardown requires callback quiescence: stop and join the analysis
    /// worker outside the audio callback. The producer/consumer ring endpoints
    /// and the tap drop with the plugin; the worker acknowledges the stop.
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.join();
        }
    }
}

/// The analysis worker thread: drains the PCM lane, runs the FFT analyzer and
/// publishes snapshots. Stopped/joined outside the audio callback.
pub struct AnalysisWorker {
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl AnalysisWorker {
    pub fn spawn(
        consumer: editor::visual::observer::PcmConsumer,
        queue: Arc<editor::visual::analysis::SnapshotQueue>,
        sample_rate: u32,
        notifier: PollSubNotifier,
        clock: Arc<Clock>,
    ) -> Self {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_clone = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut analyzer = editor::visual::analysis::Analyzer::new(sample_rate, 1);
            let mut last_rate = sample_rate;
            let mut last_gen = clock.generation();
            let mut generation = 1u64;
            let mut consumer = consumer;
            // Cross-chunk accumulation buffer: the PCM lane publishes
            // CHUNK_FRAMES (256) sample chunks but the analyzer consumes
            // HOP (512) sample windows, so a single chunk never fills a window.
            // Accumulate contiguous chunks and feed whole HOP windows. Bounded
            // (at most a couple of HOP windows of slack); allocation happens
            // only on this worker thread, never in the audio callback.
            const ACC_CAP: usize = editor::visual::analysis::HOP * 4;
            let mut acc_l: Vec<f32> = Vec::with_capacity(ACC_CAP);
            let mut acc_r: Vec<f32> = Vec::with_capacity(ACC_CAP);
            while !stop_clone.load(std::sync::atomic::Ordering::Relaxed) {
                // Device restart: reset the analyzer window/rate and bump the
                // generation so stale snapshots are discarded.
                let epoch = clock.rate();
                let cur_gen = clock.generation();
                if cur_gen != last_gen || epoch != last_rate {
                    // Gap / restart / rate change: discard partial accumulation.
                    generation += 1;
                    analyzer.set_sample_rate(epoch, generation);
                    last_rate = epoch;
                    last_gen = cur_gen;
                    acc_l.clear();
                    acc_r.clear();
                }
                let chunks = consumer.drain(editor::visual::observer::PCM_CAPACITY);
                let mut progressed = false;
                for chunk in &chunks {
                    let frames = chunk.frames as usize;
                    if frames == 0 {
                        continue;
                    }
                    progressed = true;
                    let n = frames.min(chunk.left.len()).min(chunk.right.len());
                    if acc_l.len() + n > ACC_CAP {
                        // Keep only the tail needed for the next window.
                        let drop = acc_l.len() + n - ACC_CAP;
                        acc_l.drain(..drop.min(acc_l.len()));
                        acc_r.drain(..drop.min(acc_r.len()));
                    }
                    acc_l.extend_from_slice(&chunk.left[..n]);
                    acc_r.extend_from_slice(&chunk.right[..n]);
                    // Feed whole HOP windows for contiguous FFT coverage.
                    let mut off = 0;
                    while off + editor::visual::analysis::HOP <= acc_l.len() {
                        if let Some(snap) = analyzer.push(
                            &acc_l[off..off + editor::visual::analysis::HOP],
                            &acc_r[off..off + editor::visual::analysis::HOP],
                        ) {
                            if queue.publish(snap) {
                                // Demand a UI poll/redraw so the Play visualizer
                                // consumes the new snapshot. Never waits on the
                                // UI; a hidden/closed editor simply stops polling.
                                notifier.notify();
                            }
                        }
                        off += editor::visual::analysis::HOP;
                    }
                    let consumed = off;
                    if consumed > 0 {
                        acc_l.drain(..consumed);
                        acc_r.drain(..consumed);
                    }
                }
                if chunks.is_empty() || !progressed {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            }
        });
        Self { stop, handle: Some(handle) }
    }

    pub fn join(mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
impl Default for Tide {
    fn default() -> Self {
        // Prompt 18: immutable factory bank + prepared bandlimited warp grid are
        // shared process-wide (built once off-RT). Per-instance voices/phases/
        // controls/routes/FX buffers stay private; audio holds stable Arc refs.
        let tables: Arc<[[f32; N]]> = engine::assets::tables();
        let warp = engine::assets::warp_grid();
        // Bounded keyboard lane + output observer + analysis worker are created
        // once here (non-audio owner) so `process` can drain the consumer and
        // tap the output from the first callback. The producer slot and cancel
        // state are shared with the editor Panel; the worker joins on Drop.
        let (note_producer, note_consumer, note_cancel) = editor::visual::notes::new_lane();
        let note_producer_slot = Arc::new(Mutex::new(note_producer));
        let snapshots = editor::visual::analysis::SnapshotQueue::new();
        let (pcm_tap, pcm_consumer) = editor::visual::observer::new_pcm_lane(48000);
        let notifier = PollSubNotifier::new();
        let clock = Clock::new(48000);
        let telemetry = Telemetry::new();
        let worker = AnalysisWorker::spawn(
            pcm_consumer,
            snapshots.clone(),
            48000,
            notifier.clone(),
            Arc::clone(&clock),
        );
        let controls: Arc<Controls> = Arc::default();
        let mut engine = engine::Engine::with_shared_banks(48000.);
        // Share one patch slot between the engine (RT reader) and the
        // GUI/state writer (Controls.patch_state). Off-RT bind + warm-up.
        engine.bind_patch(controls.patch_state.render_handle());
        controls.patch_state.bind_fx_rack(engine.share_fx_rack());
        Self {
            controls,
            editor: IcedEditorState::from_size(
                LogicalSize::new(
                    std::env::var("TIDE_CAPTURE_W").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(editor::WIDTH as f32),
                    std::env::var("TIDE_CAPTURE_H").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(editor::HEIGHT as f32),
                ),
                // Capture aid: TIDE_CAPTURE_SCALE sets the editor zoom factor so
                // the native capture matrix can exercise 100/125/150/200%.
                std::env::var("TIDE_CAPTURE_SCALE")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| *v > 0.0)
                    .unwrap_or(1.0),
            ),
            notifier,
            tables: tables.clone(),
            engine,
            telemetry: telemetry.clone(),
            last_ui_gen: 0,
            note_consumer: Some(note_consumer),
            note_producer_slot,
            note_cancel,
            pcm_tap: Some(pcm_tap),
            worker: Some(worker),
            snapshots,
            clock,
            mode_state: protected::mode::ModeState::new(512, false, 0),
            last_latency: 0,
            mode_delay: None,
            process_mode: ProcessMode::Realtime,
            perf: engine::telemetry::PerfInput::new(),
        }
    }
}
impl Tide {
    fn start_note(&mut self, key: u8, channel: u8, id: Option<i32>, velocity: f32) {
        let attack_ms = self.controls.attack.value();
        let sustain = self.controls.env_sustain.value();
        if self.controls.arp_on.value() {
            self.engine.arp_hold(key, channel, velocity, Origin::Host, id, 0);
        } else {
            self.engine.start_note(key, channel, id, velocity, attack_ms, sustain, Origin::Host, 0);
        }
    }
    fn stop_note(
        &mut self,
        key: Option<u8>,
        channel: Option<u8>,
        id: Option<i32>,
        choke: bool,
    ) {
        let release_ms = self.controls.release.value();
        if self.controls.arp_on.value() && !choke {
            self.engine.arp_release(key, channel, id, Some(Origin::Host), release_ms);
        } else {
            self.engine.stop_note(key, channel, id, choke, release_ms);
        }
    }
    /// Capture the current coherent sound state into a versioned patch (off-RT).
    /// Transient wheels/notes and appearance/device prefs are NOT included.
    pub fn capture_patch(&self, id: &str, name: &str) -> patch::Patch {
        let p = &self.controls;
        let sp = patch::SoundParams {
            shape: p.shape.value(), attack: p.attack.value(), release: p.release.value(),
            tone: p.tone.value(), level: p.level.value(), env_decay: p.env_decay.value(),
            env_sustain: p.env_sustain.value(), filter_mode: p.filter_mode.value() as u8,
            filter_resonance: p.filter_resonance.value(), filter_drive: p.filter_drive.value(),
            filter_mix: p.filter_mix.value(), lfo_on: p.lfo_on.value(), lfo_shape: p.lfo_shape.value() as u8,
            lfo_hz: p.lfo_hz.value(), lfo_phase: p.lfo_phase.value(), lfo_smooth: p.lfo_smooth.value(),
            lfo_sync: p.lfo_sync.value(), lfo_div: p.lfo_div.value() as u8,
            a_on: p.a_on.value(), a_oct: p.a_oct.value() as f32, a_semi: p.a_semi.value() as f32, a_fine: p.a_fine.value(),
            a_warp: p.a_warp.value(), a_uni: p.a_uni.value() as u8, a_gain: p.a_gain.value(),
            b_on: p.b_on.value(), b_position: p.shape.value(), b_oct: p.b_oct.value() as f32,
            b_semi: p.b_semi.value() as f32, b_fine: p.b_fine.value(), b_warp: p.b_warp.value(),
            b_uni: p.b_uni.value() as u8, b_gain: p.b_gain.value(),
            chorus_on: p.chorus_on.value(), chorus_rate: p.chorus_rate.value(),
            chorus_depth: p.chorus_depth.value(), chorus_mix: p.chorus_mix.value(),
            delay_on: p.delay_on.value(), delay_time: p.delay_time.value(),
            delay_feedback: p.delay_feedback.value(), delay_mix: p.delay_mix.value(),
            delay_sync: p.delay_sync.value(), delay_div: p.delay_div.value().clamp(0, crate::modulation::DELAY_DIV_COUNT - 1) as u8,
            reverb_on: p.reverb_on.value(), reverb_size: p.reverb_size.value(),
            reverb_damp: p.reverb_damp.value(), reverb_mix: p.reverb_mix.value(),
            reverb_sync: p.reverb_sync.value(), reverb_div: p.reverb_div.value().clamp(0, crate::modulation::REVERB_DIV_COUNT - 1) as u8,
            macro_motion: p.macro_motion.value(), macro_tone: p.macro_tone.value(),
            macro_space: p.macro_space.value(), macro_texture: p.macro_texture.value(),
            macro5: p.macro5.value(), macro6: p.macro6.value(),
            macro7: p.macro7.value(), macro8: p.macro8.value(),
            pitch_range: p.pitch_range.value() as u8, tempo_fallback: 120.,
        };
        let mut routes = [patch::Route::default(); 8];
        for i in 0..8 {
            routes[i] = patch::Route {
                enabled: self.controls.mod_en(i),
                source: self.controls.mod_src(i),
                dest: self.controls.mod_dst(i),
                depth: self.controls.mod_depth(i),
            };
        }
        patch::Patch {
            schema: patch::PATCH_SCHEMA, id: id.into(), name: name.into(),
            tags: vec!["User".into()], bank_id: patch::SEED_BANK.into(), bank_version: 1,
            params: sp, lfo_curve: Vec::new(), routes,
            arp: patch::ArpState {
                on: p.arp_on.value(), dir: p.arp_dir.value() as u8, div: p.arp_div.value() as u8,
                oct: p.arp_oct.value() as u8, gate: p.arp_gate.value(),
                mode: p.arp_mode.value() as u8, route: p.arp_route.value() as u8,
                pattern: self.perf.arp_pattern(),
                swing: p.arp_swing.value(), latch: p.arp_latch.value(),
            },
            osc_c: engine::osc::OscBase { on: p.c_on.value(), oct: p.c_oct.value() as f32, semi: p.c_semi.value() as f32, fine: p.c_fine.value(), bank: p.c_bank.value() as u8, pos: p.c_pos.value(), warp: p.c_warp.value(), unison: p.c_uni.value() as u8, gain: p.c_gain.value(), osc_type: p.c_type.value() as u8, shape: p.c_shape.value() as u8 },
            osc_d: engine::osc::OscBase { on: p.d_on.value(), oct: p.d_oct.value() as f32, semi: p.d_semi.value() as f32, fine: p.d_fine.value(), bank: p.d_bank.value() as u8, pos: p.d_pos.value(), warp: p.d_warp.value(), unison: p.d_uni.value() as u8, gain: p.d_gain.value(), osc_type: p.d_type.value() as u8, shape: p.d_shape.value() as u8 },
            oscx: [
                engine::osc::OscExtra { warp_mode: p.a_wmode.value() as u8, unison_mode: p.a_umode.value() as u8, stack: p.a_stack.value() as u8, width: p.a_width.value(), detune: p.a_detune.value(), blend: p.a_blend.value(), phase: p.a_phase.value(), pan: p.a_pan.value(), random_phase: p.a_rphase.value(), warp2_mode: p.a_wmode2.value() as u8, warp2: p.a_warp2.value() },
                engine::osc::OscExtra { warp_mode: p.b_wmode.value() as u8, unison_mode: p.b_umode.value() as u8, stack: p.b_stack.value() as u8, width: p.b_width.value(), detune: p.b_detune.value(), blend: p.b_blend.value(), phase: p.b_phase.value(), pan: p.b_pan.value(), random_phase: p.b_rphase.value(), warp2_mode: p.b_wmode2.value() as u8, warp2: p.b_warp2.value() },
                engine::osc::OscExtra { warp_mode: p.c_wmode.value() as u8, unison_mode: p.c_umode.value() as u8, stack: p.c_stack.value() as u8, width: p.c_width.value(), detune: p.c_detune.value(), blend: p.c_blend.value(), phase: p.c_phase.value(), pan: p.c_pan.value(), random_phase: p.c_rphase.value(), warp2_mode: p.c_wmode2.value() as u8, warp2: p.c_warp2.value() },
                engine::osc::OscExtra { warp_mode: p.d_wmode.value() as u8, unison_mode: p.d_umode.value() as u8, stack: p.d_stack.value() as u8, width: p.d_width.value(), detune: p.d_detune.value(), blend: p.d_blend.value(), phase: p.d_phase.value(), pan: p.d_pan.value(), random_phase: p.d_rphase.value(), warp2_mode: p.d_wmode2.value() as u8, warp2: p.d_warp2.value() },
            ],
            joy_x: p.joy_x.value(), joy_y: p.joy_y.value(),
            joy_xsrc: p.joy_xsrc.value() as u8, joy_ysrc: p.joy_ysrc.value() as u8,
        }
    }

    /// Capture the full v2 patch: live host params (façade) merged with the
    /// persisted non-param document (curve/bank/tempo/content/modules).
    pub fn capture_patch_v2(&self, id: &str, name: &str) -> patch::PatchV2 {
        let mut v2 = patch::PatchV2::from_v1(&self.capture_patch(id, name));
        let doc = self.controls.patch_state.doc();
        v2.lfo_curve = doc.lfo_curve;
        v2.bank_id = doc.bank_id;
        v2.bank_version = doc.bank_version;
        v2.params.tempo_fallback = doc.tempo_fallback;
        v2.content = doc.content;
        v2.modules = doc.modules;
        v2
    }

    /// Per-sample numeric control snapshot. Each host smoother's `next()` is
    /// called exactly once per rendered sample (never per voice / per block).
    fn sample_controls(&self) -> engine::SampleControls {
        let p = &self.controls;
        engine::SampleControls {
            shape: p.shape.smoothed.next(),
            attack_ms: p.attack.smoothed.next(),
            release_ms: p.release.smoothed.next(),
            decay_ms: p.env_decay.smoothed.next(),
            sustain: p.env_sustain.smoothed.next(),
            level: p.level.smoothed.next(),
            cutoff: p.tone.smoothed.next(),
            resonance: p.filter_resonance.smoothed.next(),
            drive: p.filter_drive.smoothed.next(),
            mix: p.filter_mix.smoothed.next(),
            lfo_hz: p.lfo_hz.smoothed.next(),
            lfo_phase: p.lfo_phase.smoothed.next(),
            lfo_smooth: p.lfo_smooth.smoothed.next(),
            lfo_on: p.lfo_on.value(),
            lfo_shape: p.lfo_shape.value(),
            lfo_sync: p.lfo_sync.value(),
            lfo_div: [1u32,2,4,8,16,32,64][p.lfo_div.value().clamp(0,6) as usize],
            lfo_rhythm: 0,
            tempo: 120.,
            filter_mode: p.filter_mode.value(),
            a_on: p.a_on.value(),
            a_oct: p.a_oct.value() as f32,
            a_semi: p.a_semi.value() as f32,
            a_fine: p.a_fine.value(),
            a_gain: p.a_gain.value(),
            a_warp: p.a_warp.value(),
            a_uni: p.a_uni.value() as f32,
            b_on: p.b_on.value(),
            b_position: p.shape.value(),
            b_oct: p.b_oct.value() as f32,
            b_semi: p.b_semi.value() as f32,
            b_fine: p.b_fine.value(),
            b_gain: p.b_gain.value(),
            b_warp: p.b_warp.value(),
            b_uni: p.b_uni.value() as f32,
            chorus_on: p.chorus_on.value(),
            chorus_rate: p.chorus_rate.value(),
            chorus_depth: p.chorus_depth.value(),
            chorus_mix: p.chorus_mix.value(),
            delay_on: p.delay_on.value(),
            delay_time: p.delay_time.value(),
            delay_feedback: p.delay_feedback.value(),
            delay_mix: p.delay_mix.value(),
            delay_sync: p.delay_sync.value(),
            delay_div: p.delay_div.value().clamp(0, crate::modulation::DELAY_DIV_COUNT - 1) as u8,
            reverb_on: p.reverb_on.value(),
            reverb_size: p.reverb_size.value(),
            reverb_damp: p.reverb_damp.value(),
            reverb_mix: p.reverb_mix.value(),
            reverb_sync: p.reverb_sync.value(),
            reverb_div: p.reverb_div.value().clamp(0, crate::modulation::REVERB_DIV_COUNT - 1) as u8,
            macro_motion: p.macro_motion.value(),
            macro_tone: p.macro_tone.value(),
            macro_space: p.macro_space.value(),
            macro_texture: p.macro_texture.value(),
            macro5: p.macro5.value(),
            macro6: p.macro6.value(),
            macro7: p.macro7.value(),
            macro8: p.macro8.value(),
            mod_wheel: 0.0,
            pitch_range: p.pitch_range.value() as f32,
            arp_on: p.arp_on.value(),
            arp_dir: p.arp_dir.value().clamp(0,3) as u8,
            arp_div: [4u32,8,16,32][p.arp_div.value().clamp(0,3) as usize],
            arp_oct: p.arp_oct.value().clamp(1,3) as u8,
            arp_gate: p.arp_gate.value(),
            filter_on: p.filter_on.value(),
            env_on: p.env_on.value(),
            a_bank: p.a_bank.value() as u8,
            b_bank: p.b_bank.value() as u8,
            arp_mode: p.arp_mode.value() as u8,
            arp_route: p.arp_route.value() as u8,
            arp_swing: p.arp_swing.value(),
            arp_latch: p.arp_latch.value(),
            c: engine::osc::OscBase { on: p.c_on.value(), oct: p.c_oct.value() as f32, semi: p.c_semi.value() as f32, fine: p.c_fine.value(), bank: p.c_bank.value() as u8, pos: p.c_pos.value(), warp: p.c_warp.value(), unison: p.c_uni.value() as u8, gain: p.c_gain.value(), osc_type: p.c_type.value() as u8, shape: p.c_shape.value() as u8 },
            d: engine::osc::OscBase { on: p.d_on.value(), oct: p.d_oct.value() as f32, semi: p.d_semi.value() as f32, fine: p.d_fine.value(), bank: p.d_bank.value() as u8, pos: p.d_pos.value(), warp: p.d_warp.value(), unison: p.d_uni.value() as u8, gain: p.d_gain.value(), osc_type: p.d_type.value() as u8, shape: p.d_shape.value() as u8 },
            oscx: [
                engine::osc::OscExtra { warp_mode: p.a_wmode.value() as u8, unison_mode: p.a_umode.value() as u8, stack: p.a_stack.value() as u8, width: p.a_width.value(), detune: p.a_detune.value(), blend: p.a_blend.value(), phase: p.a_phase.value(), pan: p.a_pan.value(), random_phase: p.a_rphase.value(), warp2_mode: p.a_wmode2.value() as u8, warp2: p.a_warp2.value() },
                engine::osc::OscExtra { warp_mode: p.b_wmode.value() as u8, unison_mode: p.b_umode.value() as u8, stack: p.b_stack.value() as u8, width: p.b_width.value(), detune: p.b_detune.value(), blend: p.b_blend.value(), phase: p.b_phase.value(), pan: p.b_pan.value(), random_phase: p.b_rphase.value(), warp2_mode: p.b_wmode2.value() as u8, warp2: p.b_warp2.value() },
                engine::osc::OscExtra { warp_mode: p.c_wmode.value() as u8, unison_mode: p.c_umode.value() as u8, stack: p.c_stack.value() as u8, width: p.c_width.value(), detune: p.c_detune.value(), blend: p.c_blend.value(), phase: p.c_phase.value(), pan: p.c_pan.value(), random_phase: p.c_rphase.value(), warp2_mode: p.c_wmode2.value() as u8, warp2: p.c_warp2.value() },
                engine::osc::OscExtra { warp_mode: p.d_wmode.value() as u8, unison_mode: p.d_umode.value() as u8, stack: p.d_stack.value() as u8, width: p.d_width.value(), detune: p.d_detune.value(), blend: p.d_blend.value(), phase: p.d_phase.value(), pan: p.d_pan.value(), random_phase: p.d_rphase.value(), warp2_mode: p.d_wmode2.value() as u8, warp2: p.d_warp2.value() },
            ],
            joy_x: p.joy_x.value(),
            joy_y: p.joy_y.value(),
            joy_xsrc: p.joy_xsrc.value() as u8,
            joy_ysrc: p.joy_ysrc.value() as u8,
            routes: {
                let mut r = [ModRouteSample::default(); 64];
                r[0] = ModRouteSample { enabled: p.mod_en_0.value(), source: p.mod_src_0.value(), dest: p.mod_dst_0.value(), depth: p.mod_depth_0.value() };
                r[1] = ModRouteSample { enabled: p.mod_en_1.value(), source: p.mod_src_1.value(), dest: p.mod_dst_1.value(), depth: p.mod_depth_1.value() };
                r[2] = ModRouteSample { enabled: p.mod_en_2.value(), source: p.mod_src_2.value(), dest: p.mod_dst_2.value(), depth: p.mod_depth_2.value() };
                r[3] = ModRouteSample { enabled: p.mod_en_3.value(), source: p.mod_src_3.value(), dest: p.mod_dst_3.value(), depth: p.mod_depth_3.value() };
                r[4] = ModRouteSample { enabled: p.mod_en_4.value(), source: p.mod_src_4.value(), dest: p.mod_dst_4.value(), depth: p.mod_depth_4.value() };
                r[5] = ModRouteSample { enabled: p.mod_en_5.value(), source: p.mod_src_5.value(), dest: p.mod_dst_5.value(), depth: p.mod_depth_5.value() };
                r[6] = ModRouteSample { enabled: p.mod_en_6.value(), source: p.mod_src_6.value(), dest: p.mod_dst_6.value(), depth: p.mod_depth_6.value() };
                r[7] = ModRouteSample { enabled: p.mod_en_7.value(), source: p.mod_src_7.value(), dest: p.mod_dst_7.value(), depth: p.mod_depth_7.value() };
                // Rows 8-63 are filled by the engine from the RT-safe RenderPatch
                // snapshot (module tree), not from per-sample doc access.
                r
            },
        }
    }
    fn event(&mut self, event: NoteEvent<()>) {
        match event {
            NoteEvent::NoteOn {
                key,
                channel,
                voice_id,
                velocity,
                ..
            } => {
                let Some(key) = key.number() else { return };
                let ch = channel.number().unwrap_or(0);
                // MIDI velocity-zero note-on is a note-off.
                if velocity <= 0.0 {
                    self.stop_note(Some(key), Some(ch), voice_id.id(), false);
                } else {
                    self.start_note(key, ch, voice_id.id(), velocity);
                }
            }
            NoteEvent::NoteOff {
                key,
                channel,
                voice_id,
                ..
            } => {
                self.stop_note(key.number(), channel.number(), voice_id.id(), false);
            }
            NoteEvent::Choke {
                key,
                channel,
                voice_id,
                ..
            } => {
                self.stop_note(key.number(), channel.number(), voice_id.id(), true);
            }
            NoteEvent::MidiPitchBend { channel, value, .. } => {
                // value 0..1, 0.5 = center -> normalized [-1,1], persists per channel.
                self.engine.set_bend(channel, (value - 0.5) * 2.0);
            }
            NoteEvent::MidiCC { channel, cc, value, .. } => {
                let release_ms = self.controls.release.value();
                match cc {
                    1 => self.engine.set_mod_wheel(value), // global mod wheel (most recent wins)
                    64 => self.engine.set_sustain(channel, value >= 0.5, release_ms),
                    120 => self.engine.all_sound_off(),
                    123 => self.engine.all_notes_off(release_ms),
                    121 => self.engine.reset_controllers(),
                    _ => {}
                }
            }
            NoteEvent::PolyPressure { pressure, .. } => {
                self.engine.set_aftertouch(pressure);
            }
            NoteEvent::MidiChannelPressure { pressure, .. } => {
                self.engine.set_aftertouch(pressure);
            }
            _ => {}
        }
    }
}
impl Plugin for Tide {
    const NAME: &'static str = "Tide";
    const VENDOR: &'static str = "Tide Instruments";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    type Editor = IcedEditor;
    type SysExMessage = ();
    type BackgroundTask = ();
    fn params(&self) -> Arc<dyn Params> {
        self.controls.clone()
    }
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let telemetry = self.telemetry.clone();
        // The lane, tap and worker were created in `default` (non-audio owner).
        // Share the producer slot, cancel state and snapshot queue with the
        // editor; the build closure only clones Sync handles.
        let producer_slot = self.note_producer_slot.clone();
        let perf = self.perf.clone();
        let cancel = self.note_cancel.clone();
        let snapshots = self.snapshots.clone();
        let clock = self.clock.clone();
        let resize_hint = ResizeHint::resizable()
            .with_min_logical_size(LogicalSize::new(640.0, 400.0));
        create_iced_editor(
            self.editor.clone(),
            self.controls.clone(),
            self.notifier.clone(),
            IcedNiceSettings::new().with_resize_hint(resize_hint),
            move |s, c| {
                let telemetry = telemetry.clone();
                let producer_slot = producer_slot.clone();
                let perf = perf.clone();
                let cancel = cancel.clone();
                let snapshots = snapshots.clone();
                let clock = clock.clone();
                Ok(application(
                    s,
                    c,
                    move |s: PersistentState<Arc<Controls>>, c: IcedNiceContext| {
                        let controls = s.as_ref().clone();
                        let boundary = Box::new(editor::HostBoundary::new(
                            c.nice_context.clone(),
                            controls.clone(),
                        ));
                        let mut panel = editor::Panel::new(
                            controls,
                            boundary,
                            producer_slot.clone(),
                            cancel.clone(),
                            telemetry.clone(),
                        );
                        panel.snapshots = snapshots.clone();
                        panel.clock = clock.clone();
                        panel.perf = perf.clone();
                        // Standalone audio settings: the editor receives only
                        // the controller handle + status (never live devices).
                        #[cfg(feature = "standalone")]
                        {
                            if let Some(control) =
                                nice_plug::wrapper::standalone::controller::controller()
                            {
                                panel.audio =
                                    Some(audio_settings::AudioSettingsUi::new(control));
                            }
                        }
                        // Appearance preferences live outside the host sound
                        // state; load them at boot, never from audio state.
                        panel.load_appearance();
                        #[cfg(feature = "standalone")]
                        panel.apply_capture_env();
                        panel
                    },
                    editor::Panel::update,
                    editor::Panel::view,
                )
                .font(editor::FONTS[0])
                .font(editor::FONTS[1])
                .font(editor::FONTS[2])
                .default_font(editor::BODY)
                .subscription(editor::Panel::subscription)
                .run())
            },
        )
    }
    fn activate(
        &mut self,
        _: &AudioIOLayout,
        c: &BufferConfig,
        ctx: &mut impl ActivateContext<Self>,
    ) -> bool {
        let rate = c.sample_rate;
        // Latency is reported ONLY at activation (CLAP contract); fixed during
        // processing. Fast: intrinsic D; Protected: D + pipeline L.
        self.mode_state.max_callback = c.max_buffer_size.max(1);
        self.process_mode = c.process_mode;
        let declared = self.mode_state.active_latency();
        ctx.set_latency_samples(declared);
        self.last_latency = declared;
        // Protected renders via the verified in-process core with a compensating
        // L delay (offline-safe; host reactivates on process-mode change). Fast
        // has no IPC delay.
        self.mode_delay = match self.mode_state.active {
            protected::mode::EngineMode::Protected =>
                Some(protected::mode::OfflineCompensation::new(self.mode_state.pipeline_l())),
            protected::mode::EngineMode::Fast => None,
        };
        let changed = (rate as u32) != self.clock.rate();
        // Every (re)activation is a stream discontinuity: bump generation.
        self.clock.bump();
        self.clock.rate.store(rate as u32, std::sync::atomic::Ordering::Release);
        if changed {
            self.engine.set_rate(rate);
            // Device restart: invalidate UI-owned note generations so stale
            // queued notes are discarded, and reset the output observer so the
            // analyzer resumes with the new rate/window.
            self.note_cancel.invalidate();
            if let Some(tap) = self.pcm_tap.as_mut() {
                tap.restart(rate as u32);
            }
        }
        true
    }
    fn reset(&mut self) {
        self.engine.reset();
        self.clock.bump();
        if let Some(tap) = self.pcm_tap.as_mut() {
            tap.restart(self.clock.rate());
        }
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        ctx: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Latch capture demand ONCE per callback from the UI-lifecycle atomic;
        // no per-sample GUI access, no env reads, no logging in the callback.
        let demanded = self.editor.is_open();
        let frames = buffer.samples() as u64;
        if let Some(tap) = self.pcm_tap.as_mut() {
            tap.set_demanded(demanded);
            tap.begin_callback(frames);
        }
        // Bounded keyboard lane: <=64 pops/callback (stale count against budget),
        // dense accepted prefix. Generation-cancel ordering: release old UI-owned
        // voices BEFORE applying new-generation events; ack happens in drain_into.
        if let Some(consumer) = self.note_consumer.as_mut() {
            let mut lane_buf = [
                editor::visual::notes::UiNote { on: false, key: 0, token: 0, generation: 0 };
                editor::visual::notes::NOTE_POP_BUDGET
            ];
            let count = consumer.drain_into(&mut lane_buf);
            let current_gen = self.note_cancel.generation.load(std::sync::atomic::Ordering::Acquire);
            if current_gen != self.last_ui_gen {
                let release_ms = self.controls.release.value();
                self.engine.release_ui(release_ms, false);
                self.last_ui_gen = current_gen;
            }
            for note in &lane_buf[..count] {
                let origin = Origin::Ui { generation: note.generation, token: note.token };
                if note.on {
                    let attack_ms = self.controls.attack.value();
                    let sustain = self.controls.env_sustain.value();
                    if self.controls.arp_on.value() {
                        self.engine.arp_hold(note.key, 0, 1.0, origin, None, note.token);
                    } else {
                        self.engine.start_note(note.key, 0, None, 1.0, attack_ms, sustain, origin, note.token);
                    }
                } else {
                    let release_ms = self.controls.release.value();
                    if self.controls.arp_on.value() {
                        self.engine.arp_release(Some(note.key), None, None, Some(origin), release_ms);
                    } else {
                        self.engine.stop_ui(note.token, release_ms);
                    }
                }
            }
        }
        // Apply transient GUI wheel input (lock-free read; pitch springs via GUI).
        self.engine.set_ui_bend(self.perf.ui_bend());
        self.engine.set_mod_wheel(self.perf.mod_wheel());
        self.engine.set_arp_pattern(self.perf.arp_pattern());
        let cb_start = std::time::Instant::now();
        let mut event = ctx.next_event();
        let mut peak_l = 0f32;
        let mut peak_r = 0f32;
        let mut sum_l = 0f64;
        let mut sum_r = 0f64;
        let mut clip = 0u64;
        for (i, channels) in buffer.iter_samples().enumerate() {
            while event.as_ref().is_some_and(|e| e.timing() <= i as u32) {
                self.event(event.take().unwrap());
                event = ctx.next_event();
            }
            let mut sc = self.sample_controls();
            sc.tempo = ctx.transport().tempo.unwrap_or(0.0) as f32;
            self.clock.set_tempo(resolve_tempo(sc.tempo, self.engine.render_tempo_fallback()));
            let [mut out_l, mut out_r] = self.engine.process_sample(&sc);
            if let Some(d) = self.mode_delay.as_mut() {
                let (dl, dr) = d.process(out_l, out_r);
                out_l = dl; out_r = dr;
            }
            let mut ci = 0;
            for s in channels {
                *s = if ci == 0 { out_l } else { out_r };
                ci += 1;
            }
            // True planar stereo observation (legacy engine duplicates mono).
            if demanded {
                if let Some(tap) = self.pcm_tap.as_mut() {
                    tap.tap(&[out_l], &[out_r]);
                }
            }
            let al = out_l.abs();
            let ar = out_r.abs();
            if al > peak_l { peak_l = al; }
            if ar > peak_r { peak_r = ar; }
            sum_l += (out_l * out_l) as f64;
            sum_r += (out_r * out_r) as f64;
            if al > 1.0 || ar > 1.0 { clip += 1; }
        }
        // Bounded lock-free numeric telemetry; never blocks, never allocates.
        let n = frames.max(1) as f64;
        self.telemetry.publish(
            &self.engine.ui_held,
            &self.engine.host_held,
            self.engine.active_count() as u32,
            peak_l,
            peak_r,
            (sum_l / n).sqrt() as f32,
            (sum_r / n).sqrt() as f32,
        );
        if clip > 0 {
            self.telemetry.clip.fetch_add(clip, std::sync::atomic::Ordering::Relaxed);
        }
        self.telemetry.callbacks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // Measured callback CPU load = elapsed / budget, smoothed (worker reads it).
        let elapsed = cb_start.elapsed().as_secs_f32();
        let budget = frames as f32 / self.engine.rate().max(1.0);
        let raw = if budget > 0.0 { (elapsed / budget).min(4.0) } else { 0.0 };
        let prev = f32::from_bits(self.telemetry.cpu_load.load(std::sync::atomic::Ordering::Relaxed));
        self.telemetry.publish_cpu(prev + (raw - prev) * 0.1);
        // Real finite-tail semantics: report remaining effect tail when no voices sound.
        if self.engine.active_count() == 0 {
            let tail = self.engine.effect_tail_samples();
            if tail > 0 {
                return ProcessStatus::Tail(tail);
            }
        }
        ProcessStatus::Normal
    }
}

impl Tide {
}
impl ClapPlugin for Tide {
    const CLAP_ID: &'static str = "org.tide-instruments.wavetable";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Eight-voice morphing wavetable instrument");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}
nice_export_clap!(Tide);

/// Test-only RT allocation guard (Prompt 04). Counts alloc/dealloc/realloc on the
#[cfg(test)]
mod p2a_state_tests {
    use super::*;

    #[test]
    fn persist_set_swaps_render_patch() {
        let st = PatchState::default();
        assert_eq!(st.render_handle().load().tempo_fallback, 120.0);
        let mut doc = patch::PatchDoc::default();
        doc.tempo_fallback = 90.0;
        doc.bank_id = patch::TUNED_BANK.into();
        st.set_doc(doc);
        assert_eq!(st.render_handle().load().tempo_fallback, 90.0);
        assert_eq!(st.render_handle().load().bank_id, patch::TUNED_BANK);
    }

    #[test]
    fn state_fields_roundtrip_patch_doc() {
        let c = Controls::default();
        let mut doc = patch::PatchDoc::default();
        doc.lfo_curve = vec![(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)];
        doc.tempo_fallback = 140.0;
        doc.bank_id = patch::TUNED_BANK.into();
        doc.content.wavetables = vec!["S2 Tables/Digital/FM Piano.wav".into()];
        c.patch_state.set_doc(doc.clone());
        let fields = c.serialize_fields();
        assert!(fields.contains_key("tide_patch"));
        let c2 = Controls::default();
        c2.deserialize_fields(&fields);
        assert_eq!(c2.patch_state.doc(), doc);
        let rp = c2.patch_state.render_handle().load();
        assert_eq!(rp.tempo_fallback, 140.0);
        assert_eq!(rp.bank_id, patch::TUNED_BANK);
        assert_eq!(&*rp.lfo_curve, doc.lfo_curve.as_slice());
        assert_eq!(rp.content.wavetables, doc.content.wavetables);
    }

    #[test]
    fn capture_patch_v2_merges_params_and_doc() {
        let t = Tide::default();
        let mut doc = patch::PatchDoc::default();
        doc.lfo_curve = vec![(0.0, 0.5), (1.0, 0.5)];
        doc.tempo_fallback = 100.0;
        doc.bank_id = patch::TUNED_BANK.into();
        t.controls.patch_state.set_doc(doc);
        let v2 = t.capture_patch_v2("x", "X");
        assert_eq!(v2.schema, patch::PATCH_SCHEMA_V2);
        assert_eq!(v2.lfo_curve, vec![(0.0, 0.5), (1.0, 0.5)]);
        assert_eq!(v2.bank_id, patch::TUNED_BANK);
        assert_eq!(v2.params.tempo_fallback, 100.0);
        assert!((v2.params.shape - t.controls.shape.value()).abs() < 1e-6);
    }

    #[test]
    fn v1_state_without_patch_field_loads_default_doc() {
        // Legacy host state carries params only (no "tide_patch" field): the
        // document stays at its neutral default and the render snapshot too.
        let c = Controls::default();
        c.deserialize_fields(&std::collections::BTreeMap::new());
        assert_eq!(c.patch_state.doc(), patch::PatchDoc::default());
        assert_eq!(c.patch_state.render_handle().load().tempo_fallback, 120.0);
    }

    #[test]
    fn resolve_tempo_fallback_and_override() {
        assert_eq!(resolve_tempo(0.0, 120.0), 120.0);
        assert_eq!(resolve_tempo(140.0, 120.0), 140.0);
        assert_eq!(resolve_tempo(-1.0, 90.0), 90.0);
    }

    #[test]
    fn set_doc_sanitizes_hostile_state() {
        let st = PatchState::default();
        let mut doc = patch::PatchDoc::default();
        doc.tempo_fallback = 1e30;
        doc.lfo_curve = vec![(0.0, 0.0), (0.5, 5.0), (1.0, 0.0)];
        st.set_doc(doc);
        assert_eq!(st.render_handle().load().tempo_fallback, 300.0);
        assert!(st.doc().lfo_curve.is_empty(), "invalid curve dropped");
        let mut d2 = patch::PatchDoc::default();
        d2.tempo_fallback = -5.0;
        st.set_doc(d2);
        assert_eq!(st.render_handle().load().tempo_fallback, 30.0);
    }

    #[test]
    fn set_doc_rebuilds_bound_fx_rack() {
        // C1: the production set_doc path must rebuild the engine FX rack.
        let st = PatchState::default();
        let rack = Arc::new(Mutex::new(fx::FxRack::default()));
        st.bind_fx_rack(rack.clone());
        let mut doc = patch::PatchDoc::default();
        doc.modules.fx_rack = vec![fx::FxUnitConfig { kind: 3, on: true, mix: 1.0, p: [2.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0] }];
        st.set_doc(doc);
        let r = rack.lock().unwrap();
        assert_eq!(r.units.len(), 1, "rack must rebuild from production path");
        assert_eq!(r.units[0].kind, fx::FxKind::Utils);
    }

    #[test]
    fn set_doc_concurrent_keeps_doc_render_consistent() {
        let st = std::sync::Arc::new(PatchState::default());
        let mut handles = vec![];
        for t in 0..4u32 {
            let st = st.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..200u32 {
                    let mut doc = patch::PatchDoc::default();
                    doc.tempo_fallback = 30.0 + ((t * 200 + i) % 270) as f32;
                    st.set_doc(doc);
                }
            }));
        }
        for h in handles { h.join().unwrap(); }
        assert_eq!(st.doc().tempo_fallback, st.render_handle().load().tempo_fallback);
    }
}

/// armed thread so engine-callback tests can prove no heap work in the DSP path.
#[cfg(test)]
pub mod rt_guard {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    thread_local! {
        pub static ARMED: Cell<bool> = const { Cell::new(false) };
        pub static COUNT: Cell<usize> = const { Cell::new(0) };
    }
    pub struct Counting;
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if ARMED.with(|a| a.get()) { COUNT.with(|c| c.set(c.get() + 1)); }
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            if ARMED.with(|a| a.get()) { COUNT.with(|c| c.set(c.get() + 1)); }
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            if ARMED.with(|a| a.get()) { COUNT.with(|c| c.set(c.get() + 1)); }
            unsafe { System.realloc(p, l, n) }
        }
    }
    pub fn arm() { COUNT.with(|c| c.set(0)); ARMED.with(|a| a.set(true)); }
    pub fn disarm_and_count() -> usize { ARMED.with(|a| a.set(false)); COUNT.with(|c| c.get()) }
}

#[cfg(test)]
#[global_allocator]
static RT_ALLOC: rt_guard::Counting = rt_guard::Counting;

#[cfg(test)]
mod prompt14_adapter_tests {
    use super::*;
    use nice_plug::midi::{Channel, Key, NoteEvent, VoiceID};

    fn on(key: u8, ch: u8, vel: f32) -> NoteEvent<()> {
        NoteEvent::NoteOn { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(ch), key: Key::Number(key), velocity: vel }
    }
    fn off(key: u8, ch: u8) -> NoteEvent<()> {
        NoteEvent::NoteOff { timing: 0, voice_id: VoiceID::Wildcard, channel: Channel::Number(ch), key: Key::Number(key), velocity: 1.0 }
    }
    fn cc(ch: u8, cc: u8, value: f32) -> NoteEvent<()> {
        NoteEvent::MidiCC { timing: 0, channel: ch, cc, value }
    }
    fn render(t: &mut Tide, n: usize) {
        let sc = t.sample_controls();
        for _ in 0..n { t.engine.process_sample(&sc); }
    }

    #[test]
    fn velocity_zero_note_on_is_note_off() {
        let mut t = Tide::default();
        t.event(on(69, 0, 1.0));
        render(&mut t, 500);
        assert_eq!(t.engine.active_count(), 1);
        t.event(on(69, 0, 0.0)); // velocity zero -> off
        render(&mut t, 20000);
        assert_eq!(t.engine.active_count(), 0);
    }

    #[test]
    fn pitch_bend_event_sets_channel_bend() {
        let mut t = Tide::default();
        t.event(NoteEvent::MidiPitchBend { timing: 0, channel: 2, value: 1.0 });
        assert!((t.engine.bend_norm(2) - 1.0).abs() < 1e-6);
        t.event(NoteEvent::MidiPitchBend { timing: 0, channel: 2, value: 0.5 });
        assert!(t.engine.bend_norm(2).abs() < 1e-6);
        assert_eq!(t.engine.bend_norm(0), 0.0); // other channel untouched
    }

    #[test]
    fn cc1_mod_wheel_global() {
        let mut t = Tide::default();
        t.event(cc(0, 1, 0.8));
        assert!((t.engine.mod_wheel - 0.8).abs() < 1e-6);
    }

    #[test]
    fn cc64_sustain_defers_and_releases() {
        let mut t = Tide::default();
        t.event(on(69, 0, 1.0));
        render(&mut t, 500);
        t.event(cc(0, 64, 1.0));
        t.event(off(69, 0));
        render(&mut t, 4000);
        assert_eq!(t.engine.active_count(), 1);
        t.event(cc(0, 64, 0.0));
        render(&mut t, 20000);
        assert_eq!(t.engine.active_count(), 0);
    }

    #[test]
    fn cc120_all_sound_off_and_cc123_all_notes_off() {
        let mut t = Tide::default();
        t.event(on(69, 0, 1.0));
        render(&mut t, 500);
        t.event(cc(0, 120, 1.0));
        render(&mut t, 50);
        assert_eq!(t.engine.active_count(), 0);
        t.event(on(60, 0, 1.0));
        render(&mut t, 500);
        t.event(cc(0, 123, 1.0));
        render(&mut t, 20000);
        assert_eq!(t.engine.active_count(), 0);
    }

    #[test]
    fn cc121_reset_controllers() {
        let mut t = Tide::default();
        t.event(NoteEvent::MidiPitchBend { timing: 0, channel: 0, value: 1.0 });
        t.event(cc(0, 1, 0.9));
        t.event(cc(0, 121, 1.0));
        assert_eq!(t.engine.bend_norm(0), 0.0);
        assert_eq!(t.engine.mod_wheel, 0.0);
    }
}

#[cfg(test)]
mod prompt16_tests {
    use super::*;

    #[test]
    fn capture_patch_roundtrip_coherent() {
        let t = Tide::default();
        let p = t.capture_patch("user-1", "User One");
        let j = p.to_json();
        let q = patch::Patch::from_json(&j).unwrap();
        assert_eq!(p.params, q.params);
        assert_eq!(p.routes, q.routes);
        assert_eq!(p.arp, q.arp);
        assert_eq!(j, q.to_json()); // deterministic
    }

    #[test]
    fn delay_reverb_sync_params_roundtrip_and_migrate() {
        let t = Tide::default();
        let set = |id: &str, norm: f32| unsafe {
            let ptr = t.controls.param_map().into_iter().find(|(i, _, _)| i == id).unwrap().1;
            ptr._internal_set_normalized_value(norm);
        };
        set("delay_sync", 1.0);
        set("delay_div", 7.0 / 12.0); // 1/4
        set("reverb_sync", 1.0);
        set("reverb_div", 13.0 / 14.0); // 2 BARS
        let p = t.capture_patch("s", "Synced");
        assert!(p.params.delay_sync);
        assert_eq!(p.params.delay_div, 7);
        assert!(p.params.reverb_sync);
        assert_eq!(p.params.reverb_div, 13);
        let sc = t.sample_controls();
        assert!(sc.delay_sync && sc.reverb_sync);
        assert_eq!((sc.delay_div, sc.reverb_div), (7, 13));
        let q = patch::Patch::from_json(&p.to_json()).unwrap();
        assert_eq!(p.params, q.params);
        // Old presets without the new fields load with sync off defaults.
        let old: patch::Patch = serde_json::from_str(r#"{"schema":1,"id":"old","name":"Old"}"#).unwrap();
        assert!(!old.params.delay_sync && !old.params.reverb_sync);
        assert_eq!((old.params.delay_div, old.params.reverb_div), (4, 10));
        // Out-of-range division indices are sanitized back to defaults.
        let mut bad = old.params.clone();
        bad.delay_div = 200;
        bad.reverb_div = 200;
        assert!(bad.sanitize());
        assert_eq!((bad.delay_div, bad.reverb_div), (4, 10));
    }

    #[test]
    fn capture_reflects_live_controls() {
        let mut t = Tide::default();
        let p0 = t.capture_patch("a", "A");
        assert!((p0.params.tone - 6000.).abs() < 1e-3);
        assert!(!p0.params.reverb_on);
        // factory tuned preset differs from Init (real preset differences)
        let f = patch::factory_patches();
        assert!((f[1].params.tone - 1450.).abs() < 1e-3);
        assert_ne!(f[0].params.shape, f[1].params.shape);
    }

    #[test]
    fn legacy_state_migration_preserves_old_ids() {
        // old 30-param map with non-neutral values retains them; new fields neutral
        let mut m = std::collections::BTreeMap::new();
        m.insert("shape".to_string(), 0.8);
        m.insert("tone".to_string(), 2000.0);
        m.insert("a_warp".to_string(), 0.4);
        let p = patch::Patch::from_legacy_map("Old", &m, patch::SEED_BANK);
        assert!((p.params.shape - 0.8).abs() < 1e-6);
        assert!((p.params.tone - 2000.).abs() < 1e-3);
        assert!((p.params.a_warp - 0.4).abs() < 1e-6);
        assert!(!p.params.b_on);
        assert!(!p.arp.on);
    }
}

#[cfg(test)]
mod prompt18_tests {
    use super::*;

    #[test]
    fn instances_share_immutable_assets_but_private_dsp() {
        let a = Tide::default();
        let b = Tide::default();
        // shared immutable bank + warp grid (no per-instance copy)
        assert!(Arc::ptr_eq(&a.tables, &b.tables));
        assert!(Arc::ptr_eq(&a.engine.warp, &b.engine.warp));
        // private engine state: distinct voice arrays
        assert!(!std::ptr::eq(&a.engine.voices, &b.engine.voices));
    }

    #[test]
    fn same_note_different_params_isolated() {
        let mut a = Tide::default();
        let mut b = Tide::default();
        // different cutoff -> different sound for the same note
        a.engine.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        b.engine.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let mut sa = a.sample_controls(); sa.a_warp = 0.9; sa.level = 0.6;
        let mut sb = b.sample_controls(); sb.a_warp = 0.0; sb.level = 0.6;
        let mut da = 0.0; let mut db = 0.0; let mut diff = 0.0;
        for _ in 0..4000 {
            let xa = a.engine.process_sample(&sa)[0];
            let xb = b.engine.process_sample(&sb)[0];
            da += xa * xa; db += xb * xb; diff += (xa - xb).abs();
        }
        assert!(da > 1e-4 && db > 1e-4);
        assert!(diff > 1e-3, "instances must sound independent: da={} db={} diff={}", da, db, diff);
    }

    #[test]
    fn patch_change_in_one_instance_does_not_affect_other() {
        let a = Tide::default();
        let b = Tide::default();
        // a private control snapshot edited; b stays at neutral defaults
        let mut sa = a.sample_controls();
        sa.reverb_on = true; sa.macro_texture = 1.0;
        let sb = b.sample_controls();
        assert!(!sb.reverb_on);
        assert_eq!(sb.macro_texture, 0.0);
        assert!(sa.reverb_on && sa.macro_texture == 1.0);
        // shared assets still identical (immutable)
        assert!(Arc::ptr_eq(&a.tables, &b.tables));
    }

    #[test]
    fn effect_tails_are_per_instance() {
        let mut a = Tide::default();
        let mut b = Tide::default();
        a.engine.start_note(69, 0, None, 1.0, 12., 1., Origin::Host, 0);
        let mut sa = a.sample_controls(); sa.delay_on = true; sa.delay_mix = 1.0; sa.level = 0.6;
        for _ in 0..2000 { a.engine.process_sample(&sa); }
        a.engine.stop_note(Some(69), None, None, false, 180.0);
        for _ in 0..2000 { a.engine.process_sample(&sa); }
        let tail_a = a.engine.effect_tail_samples();
        let tail_b = b.engine.effect_tail_samples();
        assert!(tail_a > 0, "a has delay tail");
        assert_eq!(tail_b, 0, "b has no tail (independent)");
    }
}

#[cfg(test)]
mod prompt20_tests {
    use super::*;

    #[test]
    fn fast_default_reports_intrinsic_latency() {
        let t = Tide::default();
        assert_eq!(t.mode_state.active, protected::mode::EngineMode::Fast);
        assert_eq!(t.mode_state.active_latency(), protected::mode::INTRINSIC_D);
        assert_eq!(t.mode_state.pipeline_l(), 0);
    }

    #[test]
    fn protected_unavailable_without_helper_stays_fast() {
        let mut t = Tide::default();
        // helper_available=false in default -> Protected request rejected
        assert!(t.mode_state.request(protected::mode::EngineMode::Protected).is_err());
        assert_eq!(t.mode_state.active, protected::mode::EngineMode::Fast);
    }

    #[test]
    fn mode_switch_only_at_quiescent_boundary() {
        let mut t = Tide::default();
        t.mode_state.helper_available = true;
        t.mode_state.helper_version = 1;
        t.mode_state.request(protected::mode::EngineMode::Protected).unwrap();
        t.mode_state.set_activated(true);
        assert!(t.mode_state.apply_quiescent().is_err());
        assert_eq!(t.mode_state.active_latency(), protected::mode::INTRINSIC_D);
        t.mode_state.set_activated(false);
        let lat = t.mode_state.apply_quiescent().unwrap();
        assert_eq!(lat, protected::mode::INTRINSIC_D + protected::pipeline_latency(512));
    }
}

#[cfg(test)]
mod adsr_chain_tests {
    use super::*;

    fn rms(t: &mut Tide, n: usize) -> f32 {
        let mut acc = 0.;
        for _ in 0..n {
            let sc = t.sample_controls();
            let x = t.engine.process_sample(&sc)[0];
            acc += x * x;
        }
        (acc / n as f32).sqrt()
    }
    fn set(t: &Tide, id: &str, norm: f32) {
        unsafe {
            let ptr = t.controls.param_map().into_iter().find(|(i, _, _)| i == id).unwrap().1;
            ptr._internal_set_normalized_value(norm);
        }
    }
    /// Mimic host initialize: seed every smoother to its current value.
    fn warm(t: &Tide) {
        for (_, ptr, _) in t.controls.param_map() {
            unsafe { ptr._internal_update_smoother(48000., true); }
        }
    }
    fn note(t: &mut Tide) {
        let a = t.controls.attack.value();
        let s = t.controls.env_sustain.value();
        t.engine.start_note(69, 0, None, 1., a, s, Origin::Host, 0);
    }

    #[test]
    fn sustain_knob_changes_held_note_level() {
        let mut loud = Tide::default();
        set(&loud, "env_sustain", 1.0);
        set(&loud, "env_decay", 0.3);
        warm(&loud);
        note(&mut loud);
        let _ = rms(&mut loud, 40000); // past the 600ms decay
        let loud_rms = rms(&mut loud, 4000);

        let mut quiet = Tide::default();
        set(&quiet, "env_sustain", 0.2);
        set(&quiet, "env_decay", 0.3);
        warm(&quiet);
        note(&mut quiet);
        let _ = rms(&mut quiet, 40000);
        let quiet_rms = rms(&mut quiet, 4000);
        assert!(quiet_rms < loud_rms * 0.5, "sustain must scale held level: {quiet_rms} vs {loud_rms}");
    }

    #[test]
    fn decay_knob_changes_held_note_decay() {
        // Same sustain, short vs long decay: measured mid-decay the short one
        // must already be nearer sustain (quieter).
        let mut long = Tide::default();
        set(&long, "env_sustain", 0.3);
        set(&long, "env_decay", 1.0); // 2000ms
        warm(&long);
        note(&mut long);
        let _ = rms(&mut long, 4800); // 100ms
        let long_rms = rms(&mut long, 4800);

        let mut short = Tide::default();
        set(&short, "env_sustain", 0.3);
        set(&short, "env_decay", 0.05); // 100ms
        warm(&short);
        note(&mut short);
        let _ = rms(&mut short, 4800);
        let short_rms = rms(&mut short, 4800);
        assert!(short_rms < long_rms * 0.8, "shorter decay must be quieter mid-note: {short_rms} vs {long_rms}");
    }

    #[test]
    fn sustain_knob_acts_immediately_mid_decay() {
        let mut t = Tide::default();
        set(&t, "env_sustain", 1.0);
        set(&t, "env_decay", 1.0); // 2000ms decay
        warm(&t);
        note(&mut t);
        let _ = rms(&mut t, 4800); // 100ms into decay
        let before = rms(&mut t, 4800);
        set(&t, "env_sustain", 0.1); // turn down while held, mid-decay
        warm(&t); // host re-targets smoothers on the next block
        // The decay must now head to the NEW sustain instead of finishing at 1.0.
        let _ = rms(&mut t, 96000); // let the redirected decay complete
        let after = rms(&mut t, 4800);
        assert!(after < before * 0.5, "sustain turn-down must redirect the decay: {before} -> {after}");
    }
}
