//! Presentation-only view model for the Tide editor.
//!
//! Typed page/scene/panel identities and the explicit action enums the shell
//! uses. Nothing here references an audio parameter: musical controls are
//! render-only (`catalog::ControlId`) and emit no mutation action.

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
}

/// Page navigation and Settings open/close. Preset arrows/favorite are inert
/// catalog controls, not navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationAction {
    Page(Page),
    SettingsOpen,
    SettingsClose,
}

/// Appearance preferences (scene, visualizer style, reduced motion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceAction {
    Scene(SceneId),
    VisualizerStyle(VisualizerStyle),
    ReducedMotion(bool),
}

/// Standalone audio-device settings. Structured only in prompt 01; the
/// controller arrives in prompt 04.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSettingsAction {
    Refresh,
    Apply,
    Revert,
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
#[derive(Debug, Clone)]
pub struct UiState {
    pub page: Page,
    pub scene: SceneId,
    pub visualizer: VisualizerStyle,
    pub reduced_motion: bool,
    pub settings_open: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            page: Page::Play,
            scene: SceneId::MidnightMatrix,
            visualizer: VisualizerStyle::default(),
            reduced_motion: false,
            settings_open: false,
        }
    }
}