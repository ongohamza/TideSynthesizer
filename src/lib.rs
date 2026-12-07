mod dsp;
mod engine;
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

const N: usize = 2048;
pub struct Tide {
    controls: Arc<Controls>,
    editor: Arc<IcedEditorState>,
    notifier: PollSubNotifier,
    tables: Arc<[[f32; N]]>,
    engine: engine::Engine,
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
        let mut tables_vec = vec![[0.; N]; bank::COUNT].into_boxed_slice();
        for i in 0..N {
            let angle = i as f32 * std::f32::consts::TAU / N as f32;
            for (index, table) in tables_vec.iter_mut().enumerate() {
                table[i] = bank::sample(index, angle);
            }
        }
        let tables: Arc<[[f32; N]]> = Arc::from(tables_vec);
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
            tables: tables.clone(),
            engine: engine::Engine::new(tables, 48000.),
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
        let attack_ms = self.controls.attack.value();
        let sustain = self.controls.env_sustain.value();
        self.engine
            .start_note(key, channel, id, velocity, attack_ms, sustain);
        self.active_keys.lock().unwrap().insert((key, channel));
    }
    fn stop_note(
        &mut self,
        key: Option<u8>,
        channel: Option<u8>,
        id: Option<i32>,
        choke: bool,
    ) {
        let release_ms = self.controls.release.value();
        self.engine.stop_note(key, channel, id, choke, release_ms);
        if let (Some(key), Some(channel)) = (key, channel) {
            self.active_keys.lock().unwrap().remove(&(key, channel));
        }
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
            filter_mode: p.filter_mode.value(),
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
        if changed {
            self.engine.set_rate(rate);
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
        self.engine.reset();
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
        let loop_start = rt_trace.then(std::time::Instant::now);
        for (i, channels) in buffer.iter_samples().enumerate() {
            // Host events at their exact sample offsets (wrapper sub-block split).
            while event.as_ref().is_some_and(|e| e.timing() <= i as u32) {
                self.event(event.take().unwrap());
                event = ctx.next_event();
            }
            // One numeric control snapshot per rendered sample: every host
            // smoother advances exactly once here (Prompt 02), after the events
            // due at this sample and before synthesis. Short immutable borrow of
            // controls ends before the mutable engine borrow.
            let sc = self.sample_controls();
            let output = self.engine.process_sample(&sc);
            for s in channels {
                *s = output
            }
            // Output observer: observes only; never alters a sample. Demand
            // tracks editor visibility (latched per sample, repaired in P03).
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
            Self::rt_report(cb_start.unwrap().elapsed(), loop_ns as u128, self.editor.is_open());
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
