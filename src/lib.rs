mod dsp;
mod bank;
mod frames;
mod presets;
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
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[cfg(feature = "standalone")]
mod audio_settings;
#[cfg(all(test, feature = "standalone"))]
mod audio_settings_tests;
use filter::FilterMode;
use modulation::LfoShape;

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
}
impl Controls {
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
            FloatParam::new(name, value, FloatRange::Linear { min, max })
                .with_unit(unit)
                .with_smoother(SmoothingStyle::Linear(10.0))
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
            // Oscillator A
            a_on: BoolParam::new("Osc A on", true),
            a_oct: IntParam::new("Osc A octave", 0, IntRange::Linear { min: -2, max: 2 }),
            a_semi: IntParam::new("Osc A semitone", 0, IntRange::Linear { min: -12, max: 12 }),
            a_fine: param("Osc A fine", 0., -100., 100., " cents"),
            a_warp: param("Osc A warp", 0., 0., 1., ""),
            a_uni: IntParam::new("Osc A unison", 1, IntRange::Linear { min: 1, max: 8 }),
            a_gain: param("Osc A gain", 1., 0., 1., ""),
            // Oscillator B
            b_on: BoolParam::new("Osc B on", false),
            b_oct: IntParam::new("Osc B octave", 0, IntRange::Linear { min: -2, max: 2 }),
            b_semi: IntParam::new("Osc B semitone", 0, IntRange::Linear { min: -12, max: 12 }),
            b_fine: param("Osc B fine", 0., -100., 100., " cents"),
            b_warp: param("Osc B warp", 0., 0., 1., ""),
            b_uni: IntParam::new("Osc B unison", 1, IntRange::Linear { min: 1, max: 8 }),
            b_gain: param("Osc B gain", 1., 0., 1., ""),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    active: bool,
    held: bool,
    key: u8,
    channel: u8,
    id: Option<i32>,
    velocity: f32,
    phase: f32,
    increment: f32,
    level: f32,
    envelope: envelope::Envelope,
}
const N: usize = 2048;
pub struct Tide {
    controls: Arc<Controls>,
    editor: Arc<IcedEditorState>,
    notifier: PollSubNotifier,
    tables: Box<[[f32; N]]>,
    voices: [Voice; 8],
    steal: usize,
    rate: f32,
    filtered: f32,
    lfo: modulation::Lfo,
    filter: filter::Filter,
    active_keys: Arc<Mutex<HashSet<(u8, u8)>>>,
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
    pub(crate) rate_epoch: Arc<std::sync::atomic::AtomicU32>,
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
        rate_epoch: Arc<std::sync::atomic::AtomicU32>,
    ) -> Self {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_clone = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut analyzer = editor::visual::analysis::Analyzer::new(sample_rate, 1);
            let mut last_rate = sample_rate;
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
                let epoch = rate_epoch.load(std::sync::atomic::Ordering::Acquire);
                if epoch != last_rate && epoch > 0 {
                    generation += 1;
                    analyzer.set_sample_rate(epoch, generation);
                    last_rate = epoch;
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
        let mut tables = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let angle = i as f32 * std::f32::consts::TAU / N as f32;
            for (index, table) in tables.iter_mut().enumerate() {
                table[i] = bank::sample(index, angle);
            }
        }
        // Bounded keyboard lane + output observer + analysis worker are created
        // once here (non-audio owner) so `process` can drain the consumer and
        // tap the output from the first callback. The producer slot and cancel
        // state are shared with the editor Panel; the worker joins on Drop.
        let (note_producer, note_consumer, note_cancel) = editor::visual::notes::new_lane();
        let note_producer_slot = Arc::new(Mutex::new(note_producer));
        let snapshots = editor::visual::analysis::SnapshotQueue::new();
        let (pcm_tap, pcm_consumer) = editor::visual::observer::new_pcm_lane(48000);
        let notifier = PollSubNotifier::new();
        let rate_epoch = Arc::new(std::sync::atomic::AtomicU32::new(48000));
        let worker = AnalysisWorker::spawn(
            pcm_consumer,
            snapshots.clone(),
            48000,
            notifier.clone(),
            Arc::clone(&rate_epoch),
        );
        Self {
            controls: Arc::default(),
            editor: IcedEditorState::from_size(
                LogicalSize::new(editor::WIDTH as f32, editor::HEIGHT as f32),
                // Capture aid: TIDE_CAPTURE_SCALE sets the editor zoom factor so
                // the native capture matrix can exercise 100/125/150/200%.
                std::env::var("TIDE_CAPTURE_SCALE")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| *v > 0.0)
                    .unwrap_or(1.0),
            ),
            notifier,
            tables,
            voices: [Voice::default(); 8],
            steal: 0,
            rate: 48000.,
            filtered: 0.,
            lfo: modulation::Lfo::default(),
            filter: filter::Filter::default(),
            active_keys: Arc::new(Mutex::new(HashSet::new())),
            note_consumer: Some(note_consumer),
            note_producer_slot,
            note_cancel,
            pcm_tap: Some(pcm_tap),
            worker: Some(worker),
            snapshots,
            rate_epoch: Arc::new(std::sync::atomic::AtomicU32::new(48000)),
        }
    }
}
impl Tide {
    fn start_note(&mut self, key: u8, channel: u8, id: Option<i32>, velocity: f32) {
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
            increment: 440. * 2f32.powf((key as f32 - 69.) / 12.) / self.rate,
            ..Voice::default()
        };
        // Trigger the expanded envelope (neutral path uses the legacy helper).
        let attack_ms = self.controls.attack.value();
        let attack_samples = (self.rate * attack_ms / 1000.0).max(1.0) as u32;
        let sustain = self.controls.env_sustain.value();
        voice.envelope.trigger(attack_samples, sustain);
        self.voices[i] = voice;
        self.active_keys.lock().unwrap().insert((key, channel));
    }
    fn stop_note(
        &mut self,
        key: Option<u8>,
        channel: Option<u8>,
        id: Option<i32>,
        choke: bool,
    ) {
        for v in &mut self.voices {
            if key.is_none_or(|k| k == v.key)
                && channel.is_none_or(|c| c == v.channel)
                && id.is_none_or(|id| Some(id) == v.id)
            {
                v.held = false;
                let release_ms = self.controls.release.value();
                let release_samples = (self.rate * release_ms / 1000.0).max(1.0) as u32;
                v.envelope.note_off(release_samples);
                if choke {
                    v.active = false;
                }
            }
        }
        if let (Some(key), Some(channel)) = (key, channel) {
            self.active_keys.lock().unwrap().remove(&(key, channel));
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
                self.start_note(key, channel.number().unwrap_or(0), voice_id.id(), velocity);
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
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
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
        let active_keys = self.active_keys.clone();
        // The lane, tap and worker were created in `default` (non-audio owner).
        // Share the producer slot, cancel state and snapshot queue with the
        // editor; the build closure only clones Sync handles.
        let producer_slot = self.note_producer_slot.clone();
        let cancel = self.note_cancel.clone();
        let snapshots = self.snapshots.clone();
        let rate_epoch = self.rate_epoch.clone();
        let resize_hint = ResizeHint::resizable()
            .with_min_logical_size(LogicalSize::new(960.0, 600.0));
        create_iced_editor(
            self.editor.clone(),
            self.controls.clone(),
            self.notifier.clone(),
            IcedNiceSettings::new().with_resize_hint(resize_hint),
            move |s, c| {
                let active_keys = active_keys.clone();
                let producer_slot = producer_slot.clone();
                let cancel = cancel.clone();
                let snapshots = snapshots.clone();
                let rate_epoch = rate_epoch.clone();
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
                            active_keys.clone(),
                        );
                        panel.snapshots = snapshots.clone();
                        panel.observed_rate = rate_epoch.clone();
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
        _: &mut impl ActivateContext<Self>,
    ) -> bool {
        let rate = c.sample_rate;
        let changed = (rate as u32) != self.rate_epoch.load(std::sync::atomic::Ordering::Relaxed);
        self.rate = rate;
        if changed {
            // Device restart: invalidate UI-owned note generations so stale
            // queued notes are discarded, and reset the output observer so the
            // analyzer resumes with the new rate/window.
            self.rate_epoch
                .store(rate as u32, std::sync::atomic::Ordering::Release);
            self.note_cancel.invalidate();
            if let Some(tap) = self.pcm_tap.as_mut() {
                tap.restart(rate as u32);
            }
        }
        true
    }
    fn reset(&mut self) {
        self.voices.fill(Voice::default());
        self.filtered = 0.;
        self.active_keys.lock().unwrap().clear();
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        ctx: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Opt-in real-time boundary trace (TIDE_RT_TRACE): measures the whole
        // callback and the output-observer section so the audio-tap overhead can
        // be reported from a real run. Off by default; never allocates in the
        // hot path when unset.
        let rt_trace = std::env::var_os("TIDE_RT_TRACE").is_some();
        let cb_start = rt_trace.then(std::time::Instant::now);
        // Bounded keyboard lane: at most 64 UI events per callback, stale
        // generations discarded, cancellation acknowledged. Allocation-free
        // (fixed stack array). Host MIDI stays on its host event path below.
        if let Some(consumer) = self.note_consumer.as_mut() {
            let mut lane_buf = [
                editor::visual::notes::UiNote {
                    on: false,
                    key: 0,
                    token: 0,
                    generation: 0,
                };
                editor::visual::notes::NOTE_POP_BUDGET
            ];
            let count = consumer.drain_into(&mut lane_buf);
            for note in &lane_buf[..count] {
                if note.on {
                    self.start_note(note.key, 0, None, 1.0);
                } else {
                    self.stop_note(Some(note.key), Some(0), None, false);
                }
            }
            if count > 0 {
                // The onscreen keyboard paints held notes from the shared
                // active_keys set, which this callback just updated. Demand a
                // UI poll/redraw so the canvas repaints the new held state
                // (a release must not leave a stuck accent). Never waits on the
                // UI; a hidden/closed editor simply stops polling.
                self.notifier.notify();
            }
        }
        let mut event = ctx.next_event();
        // Extract smoothed/modulated values before the loop so the immutable
        // borrow of self.controls ends before self.event() needs &mut self.
        let (shape, attack_ms, release_ms, decay_ms, sustain, level, base_cutoff, filter_resonance, filter_drive, filter_mix, lfo_hz, lfo_phase, lfo_smooth) = {
            let p = &self.controls;
            (
                p.shape.smoothed.next(),
                p.attack.smoothed.next(),
                p.release.smoothed.next(),
                p.env_decay.smoothed.next(),
                p.env_sustain.smoothed.next(),
                p.level.smoothed.next(),
                p.tone.smoothed.next(),
                p.filter_resonance.smoothed.next(),
                p.filter_drive.smoothed.next(),
                p.filter_mix.smoothed.next(),
                p.lfo_hz.smoothed.next(),
                p.lfo_phase.smoothed.next(),
                p.lfo_smooth.smoothed.next(),
            )
        };
        let (lfo_on, lfo_shape, filter_mode) = {
            let p = &self.controls;
            (p.lfo_on.value(), p.lfo_shape.value(), p.filter_mode.value())
        };
        let attack = 1000. / (self.rate * attack_ms);
        let release = 1000. / (self.rate * release_ms);
        let attack_samples = (self.rate * attack_ms / 1000.0).max(1.0) as u32;
        let decay_samples = (self.rate * decay_ms / 1000.0).max(0.0) as u32;
        let legacy_envelope = decay_ms <= 0.0 && sustain >= 0.999;

        // LFO 1 — global modulation oscillator.
        let mut lfo_state = self.lfo;
        let lfo_output = lfo_state.tick(lfo_hz, lfo_smooth, self.rate, lfo_phase, lfo_shape, lfo_on);
        self.lfo = lfo_state;

        // Cutoff with LFO modulation (±0.5 octaves).
        let cutoff = base_cutoff * 2.0_f32.powf(lfo_output * 0.5);

        let legacy_filter = matches!(filter_mode, FilterMode::LegacyLP6);

        let alpha = 1. - (-std::f32::consts::TAU * cutoff / self.rate).exp();
        let (left, right, fraction) = bank::position(shape);

        let open_flag = self.editor.is_open();
        let loop_start = rt_trace.then(std::time::Instant::now);
        for (i, channels) in buffer.iter_samples().enumerate() {
            while event.as_ref().is_some_and(|e| e.timing() <= i as u32) {
                self.event(event.take().unwrap());
                event = ctx.next_event();
            }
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
                    // Expanded ADSR path.
                    v.level = v.envelope.tick(attack_samples, decay_samples);
                }
                if !v.held && v.level <= 0. {
                    v.active = false;
                    continue;
                }
                let x = v.phase * N as f32;
                let j = x as usize % N;
                let k = (j + 1) % N;
                let sample = |t: &[f32; N]| t[j] + (t[k] - t[j]) * x.fract();
                let wave = if v.increment * 5. < 0.5 {
                    dsp::blend(sample(&self.tables[left]), sample(&self.tables[right]), fraction)
                } else {
                    sample(&self.tables[0])
                };
                sum += wave * v.level * v.velocity;
                v.phase = (v.phase + v.increment).fract();
            }
            let driven = filter::drive(sum, filter_drive);
            let processed = if legacy_filter {
                // Original one-pole helper path — unchanged.
                dsp::lowpass(self.filtered, driven, alpha)
            } else {
                // New biquad filter path.
                self.filter.mode = filter_mode;
                self.filter.process(driven, cutoff, filter_resonance, self.rate)
            };
            // Mix dry and processed.
            self.filtered = filter::mix(sum, processed, filter_mix);
            // Stop inaudible filter tails before they enter the subnormal range.
            if self.filtered.abs() < 1.0e-20 {
                self.filtered = 0.0;
            }
            let output = self.filtered * level * 0.125;
            for s in channels {
                *s = output
            }
            // Output observer: copy the final stereo output into the bounded
            // accumulator. Observes only; never alters a sample or a parameter.
            // Gated by editor visibility so a hidden/closed editor stops
            // demanding capture (the tap only copies; audio is never affected).
            // The demand flag tracks editor visibility: raised while the GUI is
            // open so the Play visualizer reflects real output, dropped when it
            // closes so a hidden editor stops demanding capture.
            let open = self.editor.is_open();
            if let Some(tap) = self.pcm_tap.as_mut() {
                tap.set_demanded(open);
                if open {
                    tap.tap_mono(output);
                }
            }
        }
        if rt_trace {
            let loop_ns = loop_start.unwrap().elapsed().as_nanos();
            Self::rt_report(cb_start.unwrap().elapsed(), loop_ns as u128, open_flag);
        }
        ProcessStatus::Normal
    }
}

impl Tide {
    /// Aggregate the opt-in real-time trace: every 480 callbacks print the mean
    /// whole-callback and observer-section durations (ns) so the audio-tap
    /// overhead is a measured number, not an estimate. Static counters; the
    /// trace is off unless TIDE_RT_TRACE is set.
    fn rt_report(cb_ns_total: std::time::Duration, tap_ns: u128, open: bool) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNT: AtomicU64 = AtomicU64::new(0);
        static CB_SUM: AtomicU64 = AtomicU64::new(0);
        static TAP_SUM: AtomicU64 = AtomicU64::new(0);
        static WIN_N: AtomicU64 = AtomicU64::new(0);
        static WIN_CB: AtomicU64 = AtomicU64::new(0);
        static WIN_TAP: AtomicU64 = AtomicU64::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        CB_SUM.fetch_add(cb_ns_total.as_nanos() as u64, Ordering::Relaxed);
        TAP_SUM.fetch_add(tap_ns as u64, Ordering::Relaxed);
        // Report every 480 callbacks over the *window since the last report*
        // (a running mean is dominated by start-up warmup and hides the steady
        // state), plus the all-time mean for reference.
        if n % 480 == 0 {
            let wn = WIN_N.swap(0, Ordering::Relaxed);
            let wcb = WIN_CB.swap(0, Ordering::Relaxed);
            let wtap = WIN_TAP.swap(0, Ordering::Relaxed);
            let all_cb = CB_SUM.load(Ordering::Relaxed) / n as u64;
            let all_tap = TAP_SUM.load(Ordering::Relaxed) / n as u64;
            if wn > 0 {
                eprintln!(
                    "RT trace: callbacks={n} window_callback_ns={:.0} window_observer_ns={:.0} alltime_callback_ns={all_cb} alltime_observer_ns={all_tap} open={open}",
                    wcb as f64 / wn as f64,
                    wtap as f64 / wn as f64,
                );
            }
        } else {
            WIN_N.fetch_add(1, Ordering::Relaxed);
            WIN_CB.fetch_add(cb_ns_total.as_nanos() as u64, Ordering::Relaxed);
            WIN_TAP.fetch_add(tap_ns as u64, Ordering::Relaxed);
        }
    }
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
