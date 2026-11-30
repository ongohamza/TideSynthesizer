mod dsp;
mod bank;
mod frames;
mod presets;
mod editor;
#[cfg(feature = "preview")]
pub use editor::render_preview;
use nice_plug::{editor::dpi::LogicalSize, prelude::*};
use nice_plug_iced::{
    IcedEditor, IcedEditorState, IcedNiceSettings, application, create_iced_editor,
    iced::PollSubNotifier,
};
use std::sync::Arc;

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
        Self {
            controls: Arc::default(),
            editor: IcedEditorState::from_size(
                LogicalSize::new(editor::WIDTH as f32, editor::HEIGHT as f32),
                1.0,
            ),
            notifier: PollSubNotifier::new(),
            tables,
            voices: [Voice::default(); 8],
            steal: 0,
            rate: 48000.,
            filtered: 0.,
        }
    }
}
impl Tide {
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
                let i = self
                    .voices
                    .iter()
                    .position(|v| !v.active)
                    .unwrap_or(self.steal);
                self.steal = (i + 1) % self.voices.len();
                self.voices[i] = Voice {
                    active: true,
                    held: true,
                    key,
                    channel: channel.number().unwrap_or(0),
                    id: voice_id.id(),
                    velocity,
                    increment: 440. * 2f32.powf((key as f32 - 69.) / 12.) / self.rate,
                    ..Voice::default()
                };
            }
            NoteEvent::NoteOff {
                key,
                channel,
                voice_id,
                ..
            }
            | NoteEvent::Choke {
                key,
                channel,
                voice_id,
                ..
            } => {
                for v in &mut self.voices {
                    if key.number().is_none_or(|k| k == v.key)
                        && channel.number().is_none_or(|c| c == v.channel)
                        && voice_id.id().is_none_or(|id| Some(id) == v.id)
                    {
                        v.held = false;
                        if matches!(event, NoteEvent::Choke { .. }) {
                            v.active = false;
                        }
                    }
                }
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
        create_iced_editor(
            self.editor.clone(),
            self.controls.clone(),
            self.notifier.clone(),
            IcedNiceSettings::new(),
            |s, c| {
                Ok(application(
                    s,
                    c,
                    editor::Panel::new,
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
        self.rate = c.sample_rate;
        true
    }
    fn reset(&mut self) {
        self.voices.fill(Voice::default());
        self.filtered = 0.;
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        ctx: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut event = ctx.next_event();
        for (i, channels) in buffer.iter_samples().enumerate() {
            while event.as_ref().is_some_and(|e| e.timing() <= i as u32) {
                self.event(event.take().unwrap());
                event = ctx.next_event();
            }
            let p = &self.controls;
            let shape = p.shape.smoothed.next();
            let attack = 1000. / (self.rate * p.attack.smoothed.next());
            let release = 1000. / (self.rate * p.release.smoothed.next());
            let alpha = 1. - (-std::f32::consts::TAU * p.tone.smoothed.next() / self.rate).exp();
            let (left, right, fraction) = bank::position(shape);
            let mut sum = 0.;
            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                v.level = if v.held {
                    dsp::attack(v.level, attack)
                } else {
                    dsp::release(v.level, release)
                };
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
            self.filtered = dsp::lowpass(self.filtered, sum, alpha);
            // Stop inaudible filter tails before they enter the subnormal range.
            if self.filtered.abs() < 1.0e-20 {
                self.filtered = 0.0;
            }
            let output = self.filtered * p.level.smoothed.next() * 0.125;
            for s in channels {
                *s = output
            }
        }
        ProcessStatus::Normal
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
