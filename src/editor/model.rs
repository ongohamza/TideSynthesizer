//! Presentation-only view model for the Tide editor.
//!
//! Typed page/scene/panel identities and the explicit action enums the shell
//! uses. Nothing here references an audio parameter: musical controls are
//! render-only (`catalog::ControlId`) and emit no mutation action. Appearance
//! state (scene, theme draft, visualizer preferences) lives entirely outside the
//! host parameter set.

use super::theme::{CompiledTheme, Palette, builtin};
use nice_plug_iced::iced::widget::text_editor;
use std::path::PathBuf;

/// The six editor pages. PLAY is the opening page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Play,
    Synth,
    Fx,
    Mod,
    Arp,
    Settings,
}

impl Page {
    #[allow(dead_code)]
    pub const ALL: [Page; 6] = [
        Page::Play,
        Page::Synth,
        Page::Fx,
        Page::Mod,
        Page::Arp,
        Page::Settings,
    ];

    /// Navigation-strip label. PLAY sits immediately left of SYNTH.
    pub fn nav_label(self) -> &'static str {
        match self {
            Page::Play => "PLAY",
            Page::Synth => "SYNTH",
            Page::Fx => "FX",
            Page::Mod => "MOD",
            Page::Arp => "ARP",
            Page::Settings => "SETTINGS",
        }
    }
}

/// The ten native scenes. Midnight Matrix is the first-use default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SceneId {
    #[default]
    MidnightMatrix,
    GraphiteStudio,
    IvoryConsole,
    AmberInstrument,
    PolarPrecision,
    DeepCurrent,
    CopperRack,
    VioletPerformance,
    SlateWorkbench,
    SilverSignal,
}

impl SceneId {
    pub const ALL: [SceneId; 10] = [
        SceneId::MidnightMatrix,
        SceneId::GraphiteStudio,
        SceneId::IvoryConsole,
        SceneId::AmberInstrument,
        SceneId::PolarPrecision,
        SceneId::DeepCurrent,
        SceneId::CopperRack,
        SceneId::VioletPerformance,
        SceneId::SlateWorkbench,
        SceneId::SilverSignal,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SceneId::MidnightMatrix => "midnight-matrix",
            SceneId::GraphiteStudio => "graphite-studio",
            SceneId::IvoryConsole => "ivory-console",
            SceneId::AmberInstrument => "amber-instrument",
            SceneId::PolarPrecision => "polar-precision",
            SceneId::DeepCurrent => "deep-current",
            SceneId::CopperRack => "copper-rack",
            SceneId::VioletPerformance => "violet-performance",
            SceneId::SlateWorkbench => "slate-workbench",
            SceneId::SilverSignal => "silver-signal",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SceneId::MidnightMatrix => "Midnight Matrix",
            SceneId::GraphiteStudio => "Graphite Studio",
            SceneId::IvoryConsole => "Ivory Console",
            SceneId::AmberInstrument => "Amber Instrument",
            SceneId::PolarPrecision => "Polar Precision",
            SceneId::DeepCurrent => "Deep Current",
            SceneId::CopperRack => "Copper Rack",
            SceneId::VioletPerformance => "Violet Performance",
            SceneId::SlateWorkbench => "Slate Workbench",
            SceneId::SilverSignal => "Silver Signal",
        }
    }
}

/// Stable panel identities shared by the scene compositions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PanelId {
    Header,
    Nav,
    Browser,
    OscA,
    OscB,
    Filter,
    Env,
    Lfo,
    Chorus,
    Delay,
    Reverb,
    Macros,
    ModRows,
    Arp,
    PlayVisual,
    Keyboard,
    Footer,
    SettingsAppearance,
    SettingsAudio,
    SettingsEngine,
}

/// Appearance-only quality preference (renders fully in prompt 03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    Eco,
    #[default]
    Balanced,
    High,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Eco, Quality::Balanced, Quality::High];

    pub fn name(self) -> &'static str {
        match self {
            Quality::Eco => "Eco",
            Quality::Balanced => "Balanced",
            Quality::High => "High",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Quality::Eco => "eco",
            Quality::Balanced => "balanced",
            Quality::High => "high",
        }
    }

    pub fn from_id(id: &str) -> Quality {
        match id {
            "eco" => Quality::Eco,
            "high" => Quality::High,
            _ => Quality::Balanced,
        }
    }

    /// Decorative-instance ceiling (spec: Eco 512 / Balanced 2048 / High 4096).
    pub fn instance_ceiling(self) -> u32 {
        match self {
            Quality::Eco => 512,
            Quality::Balanced => 2048,
            Quality::High => 4096,
        }
    }
}

/// Where a theme draft came from: a bundled built-in, a user file, or unsaved
/// edits. Bundled themes are protected: Save As always creates a new ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeOrigin {
    Builtin(SceneId),
    User(PathBuf),
    Unsaved,
}

/// The editable theme draft, kept distinct from the committed theme and the
/// last valid preview. `content` is the live text-editor buffer.
#[derive(Clone)]
pub struct ThemeDraft {
    pub content: text_editor::Content,
    pub origin: ThemeOrigin,
    /// Last successfully compiled draft (live preview source).
    pub preview: Option<CompiledTheme>,
    /// The source text that produced `preview` (Apply commits this source).
    pub preview_source: String,
    /// Readable diagnostics for the most recent failed compile/save.
    pub diagnostics: String,
    /// Monotonic draft revision; stale worker results are ignored by tag.
    pub revision: u64,
}

impl ThemeDraft {
    pub fn for_source(source: &str, origin: ThemeOrigin) -> Self {
        Self {
            content: text_editor::Content::with_text(source),
            origin,
            preview: None,
            preview_source: String::new(),
            diagnostics: String::new(),
            revision: 0,
        }
    }

    pub fn source(&self) -> String {
        self.content.text()
    }

    pub fn set_source(&mut self, source: &str, origin: ThemeOrigin) {
        self.content = text_editor::Content::with_text(source);
        self.origin = origin;
        self.preview = None;
        self.preview_source.clear();
        self.diagnostics.clear();
        self.revision += 1;
    }
}

/// The four Play visualizer styles (appearance-only until prompt 03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualizerStyle {
    #[default]
    SpectralFlow,
    FragmentField,
    SignalLab,
    AuroraRings,
}

impl VisualizerStyle {
    pub const ALL: [VisualizerStyle; 4] = [
        VisualizerStyle::SpectralFlow,
        VisualizerStyle::FragmentField,
        VisualizerStyle::SignalLab,
        VisualizerStyle::AuroraRings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            VisualizerStyle::SpectralFlow => "Spectral Flow",
            VisualizerStyle::FragmentField => "Fragment Field",
            VisualizerStyle::SignalLab => "Signal Lab",
            VisualizerStyle::AuroraRings => "Aurora Rings",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            VisualizerStyle::SpectralFlow => "spectral-flow",
            VisualizerStyle::FragmentField => "fragment-field",
            VisualizerStyle::SignalLab => "signal-lab",
            VisualizerStyle::AuroraRings => "aurora-rings",
        }
    }

    pub fn from_id(id: &str) -> VisualizerStyle {
        match id {
            "fragment-field" => VisualizerStyle::FragmentField,
            "signal-lab" => VisualizerStyle::SignalLab,
            "aurora-rings" => VisualizerStyle::AuroraRings,
            _ => VisualizerStyle::SpectralFlow,
        }
    }
}

/// Page navigation and Settings open/close. Preset arrows/favorite are inert
/// catalog controls, not navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationAction {
    Page(Page),
    SettingsOpen,
    SettingsClose,
}

/// Appearance preferences and theme editing. Scene/palette apply never loads a
/// sound preset or restarts audio; theme file IO and dialogs run as tasks.
#[derive(Debug, Clone)]
pub enum AppearanceAction {
    Scene(SceneId),
    VisualizerStyle(VisualizerStyle),
    Quality(Quality),
    ReducedMotion(bool),
    AnimationPause(bool),
    /// A text-editor action from the CSS draft buffer.
    ThemeEditor(text_editor::Action),
    /// Compile the draft now (the debounced tick). Reserved for a manual
    /// "compile now" affordance; the debounced worker covers editing.
    #[allow(dead_code)]
    ThemePreviewNow,
    ThemeApply,
    ThemeRevert,
    ThemeResetBuiltin,
    /// Load a user theme by id into the draft.
    ThemePickUser(String),
    ThemeImport,
    ThemeSave,
    ThemeSaveAs,
    ThemeExport,
    /// Preset folder preference editing (Settings PRESETS panel).
    PresetFolder(String),
    PresetFolderBrowse,
    PresetFolderApply,
}

/// Which native dialog a [`ThemeIo::Dialog`] result belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogOp {
    Import,
    Save,
    SaveAs,
    Export,
}

/// Worker/dialog results. Every variant carries the editor generation and draft
/// revision it was requested for, so a late result cannot revert a newer draft
/// or mutate a closed editor.
#[derive(Debug, Clone)]
pub enum ThemeIo {
    Compiled {
        generation: u64,
        revision: u64,
        source: String,
        result: Result<CompiledTheme, String>,
    },
    Loaded {
        generation: u64,
        revision: u64,
        source: String,
        origin: ThemeOrigin,
        result: Result<CompiledTheme, String>,
    },
    Dialog {
        generation: u64,
        op: DialogOp,
        path: Option<PathBuf>,
    },
    /// A worker finished writing a theme file. `path` is `None` on failure.
    Written {
        generation: u64,
        op: DialogOp,
        path: Option<PathBuf>,
        error: Option<String>,
    },
    PrefsSaved {
        ok: bool,
        message: String,
    },
}

/// Standalone audio-device settings. Structured only in prompt 01; the
/// controller arrives in prompt 04.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum AudioSettingsAction {
    Refresh,
    Apply,
    Revert,
    /// Select a backend by id (see `BackendId::id`).
    Backend(String),
    /// Select an output device by name; empty clears to default.
    Device(String),
    /// Select the output channel count.
    Channels(u16),
    /// Select the sample rate.
    Rate(u32),
    /// Select a buffer request; 0 = Automatic.
    Buffer(u32),
}

/// Onscreen keyboard note actions, forwarded to the established note transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardAction {
    On { key: u8 },
    Off { key: u8 },
    /// Drag from one key to another: release `from`, press `to`.
    Glide { from: u8, to: u8 },
}

/// UI preferences kept outside the audio patch / host parameter set.
/// `palette` and `committed` drive the shell; `draft` is the editing buffer.
pub struct UiState {
    pub page: Page,
    pub scene: SceneId,
    pub visualizer: VisualizerStyle,
    pub quality: Quality,
    pub reduced_motion: bool,
    pub animation_pause: bool,
    pub settings_open: bool,
    /// The palette the shell paints with (committed, or live preview).
    pub palette: Palette,
    /// Auto-fit/zoom-scaled palette used for rendering (refreshed each view).
    pub scaled_palette: std::cell::RefCell<Palette>,
    /// The committed theme (what persistence records).
    pub committed: CompiledTheme,
    /// The committed theme's source text and origin (for Revert / persistence).
    pub committed_source: String,
    pub committed_origin: ThemeOrigin,
    pub draft: ThemeDraft,
    /// Cached user-theme scan (refreshed on Settings open and after writes).
    pub user_themes: Vec<super::theme::store::UserTheme>,
    /// Editor generation: bumped on Settings open/close so late worker results
    /// from a closed editor are ignored.
    pub generation: u64,
    /// The key currently held by a pointer gesture, released on scene switch.
    pub pointer_held_key: Option<u8>,
    /// The UI note token bound to the pointer-held key, so a release only
    /// cancels that press (a stale off cannot release a newer note).
    pub pointer_held_token: Option<u64>,
    /// Waveform visualization mode per osc (0=2D wireframe, 1=3D family).
    pub wave_a_mode: u8,
    pub wave_b_mode: u8,
    pub wave_c_mode: u8,
    pub wave_d_mode: u8,
    /// Envelope graph display scale (0=FIT, 1=0..2s, 2=0..5s).
    pub env_scale: u8,
    /// Pigments-style preset dropdown open (overlay below header).
    pub preset_open: bool,
    /// Active preset folder preference (empty = default).
    pub preset_folder: String,
    /// User UI zoom multiplier (auto-fit multiplies this).
    pub zoom: f32,
    /// Last consumed visual snapshot, retained so a view rebuild landing between
    /// worker publishes never renders a blank frame (flicker-free, monotonic time).
    pub last_visual: std::cell::RefCell<Option<super::visual::analysis::VisualSnapshot>>,
}

impl Default for UiState {
    fn default() -> Self {
        let committed = builtin(SceneId::MidnightMatrix);
        let source = super::theme::compile::builtin_source(SceneId::MidnightMatrix);
        Self {
            page: Page::Play,
            scene: SceneId::MidnightMatrix,
            visualizer: VisualizerStyle::default(),
            quality: Quality::default(),
            reduced_motion: false,
            animation_pause: false,
            settings_open: false,
            palette: Palette::from_theme(&committed),
            scaled_palette: std::cell::RefCell::new(Palette::from_theme(&committed)),
            committed,
            committed_source: source.to_string(),
            committed_origin: ThemeOrigin::Builtin(SceneId::MidnightMatrix),
            draft: ThemeDraft::for_source(source, ThemeOrigin::Builtin(SceneId::MidnightMatrix)),
            user_themes: Vec::new(),
            generation: 0,
            pointer_held_key: None,
            pointer_held_token: None,
            wave_a_mode: 0,
            wave_b_mode: 0,
            wave_c_mode: 0,
            wave_d_mode: 0,
            env_scale: 0,
            preset_open: false,
            preset_folder: String::new(),
            zoom: 1.0,
            last_visual: std::cell::RefCell::new(None),
        }
    }
}