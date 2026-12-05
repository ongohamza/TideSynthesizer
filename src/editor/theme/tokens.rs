//! Single source of token metadata for the Tide v1 theme format.
//!
//! Mirrors `themes/theme-schema.json` (45 tokens) as typed specs. Diagnostics,
//! the visual editors and the canonical exporter all read this table; there is
//! no second parser and no regex/string-split CSS handling.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One of the four required metadata fields.
    Meta,
    /// `#RRGGBB` / `#RRGGBBAA`.
    Color,
    /// Logical-pixel length.
    Px,
    /// Unit interval `[0, 1]`.
    UnitInterval,
    /// Bare identifier enum.
    EnumIdent,
    /// Quoted-string enum.
    QuotedEnum,
}

pub struct TokenSpec {
    pub name: &'static str,
    pub kind: Kind,
    pub min: f32,
    pub max: f32,
    pub enums: &'static [&'static str],
    pub required: bool,
}

const SCENE_IDS: &[&str] = &[
    "graphite-studio",
    "ivory-console",
    "midnight-matrix",
    "amber-instrument",
    "polar-precision",
    "deep-current",
    "copper-rack",
    "violet-performance",
    "slate-workbench",
    "silver-signal",
];

const MATERIALS: &[&str] = &["flat", "matte", "brushed", "anodized", "wood"];
const KNOB_STYLES: &[&str] = &["flat", "beveled", "metal"];
const WAVEFORM_STYLES: &[&str] = &["line", "wireframe", "filled"];
const METER_STYLES: &[&str] = &["segments", "continuous"];
const FONTS: &[&str] = &["Barlow", "IBM Plex Mono"];

macro_rules! spec {
    ($name:literal, $kind:ident, $req:expr) => {
        TokenSpec {
            name: $name,
            kind: Kind::$kind,
            min: 0.0,
            max: 0.0,
            enums: &[],
            required: $req,
        }
    };
    ($name:literal, $kind:ident, $req:expr, $min:expr, $max:expr) => {
        TokenSpec {
            name: $name,
            kind: Kind::$kind,
            min: $min,
            max: $max,
            enums: &[],
            required: $req,
        }
    };
    ($name:literal, $kind:ident, $req:expr, $enums:expr) => {
        TokenSpec {
            name: $name,
            kind: Kind::$kind,
            min: 0.0,
            max: 0.0,
            enums: $enums,
            required: $req,
        }
    };
}

/// All 45 tokens in schema order.
pub const TOKENS: &[TokenSpec] = &[
    spec!("--tide-theme-version", Meta, true),
    spec!("--tide-theme-id", Meta, true),
    spec!("--tide-theme-name", Meta, true),
    spec!("--tide-scene", Meta, true, SCENE_IDS),
    spec!("--tide-background", Color, false),
    spec!("--tide-panel", Color, false),
    spec!("--tide-raised", Color, false),
    spec!("--tide-display", Color, false),
    spec!("--tide-border", Color, false),
    spec!("--tide-text", Color, false),
    spec!("--tide-muted", Color, false),
    spec!("--tide-accent", Color, false),
    spec!("--tide-mod-accent", Color, false),
    spec!("--tide-selection", Color, false),
    spec!("--tide-selection-text", Color, false),
    spec!("--tide-knob-face", Color, false),
    spec!("--tide-key-white", Color, false),
    spec!("--tide-key-black", Color, false),
    spec!("--tide-meter-low", Color, false),
    spec!("--tide-meter-hot", Color, false),
    spec!("--tide-danger", Color, false),
    spec!("--tide-disabled", Color, false),
    spec!("--tide-font-size", Px, false, 11.0, 18.0),
    spec!("--tide-font-small", Px, false, 10.0, 16.0),
    spec!("--tide-font-title", Px, false, 18.0, 32.0),
    spec!("--tide-panel-padding", Px, false, 8.0, 24.0),
    spec!("--tide-panel-gap", Px, false, 4.0, 20.0),
    spec!("--tide-panel-radius", Px, false, 0.0, 20.0),
    spec!("--tide-control-radius", Px, false, 0.0, 12.0),
    spec!("--tide-border-width", Px, false, 0.0, 2.0),
    spec!("--tide-knob-diameter", Px, false, 32.0, 64.0),
    spec!("--tide-macro-diameter", Px, false, 44.0, 88.0),
    spec!("--tide-keyboard-height", Px, false, 72.0, 160.0),
    spec!("--tide-sidebar-width", Px, false, 176.0, 320.0),
    spec!("--tide-header-height", Px, false, 44.0, 80.0),
    spec!("--tide-control-height", Px, false, 24.0, 44.0),
    spec!("--tide-glow-strength", UnitInterval, false, 0.0, 1.0),
    spec!("--tide-shadow-strength", UnitInterval, false, 0.0, 1.0),
    spec!("--tide-waveform-opacity", UnitInterval, false, 0.0, 1.0),
    spec!("--tide-material", EnumIdent, false, MATERIALS),
    spec!("--tide-knob-style", EnumIdent, false, KNOB_STYLES),
    spec!("--tide-waveform-style", EnumIdent, false, WAVEFORM_STYLES),
    spec!("--tide-meter-style", EnumIdent, false, METER_STYLES),
    spec!("--tide-font-family", QuotedEnum, false, FONTS),
    spec!("--tide-numeric-font-family", QuotedEnum, false, FONTS),
];

#[allow(dead_code)]
pub fn spec(name: &str) -> Option<&'static TokenSpec> {
    TOKENS.iter().find(|s| s.name == name)
}

pub fn index_of(name: &str) -> Option<usize> {
    TOKENS.iter().position(|s| s.name == name)
}

// Stable indices into CompiledTheme arrays.
pub const IDX_COLOR_BACKGROUND: usize = 0;
pub const IDX_COLOR_PANEL: usize = 1;
pub const IDX_COLOR_RAISED: usize = 2;
pub const IDX_COLOR_DISPLAY: usize = 3;
pub const IDX_COLOR_BORDER: usize = 4;
pub const IDX_COLOR_TEXT: usize = 5;
pub const IDX_COLOR_MUTED: usize = 6;
pub const IDX_COLOR_ACCENT: usize = 7;
pub const IDX_COLOR_MOD_ACCENT: usize = 8;
pub const IDX_COLOR_SELECTION: usize = 9;
pub const IDX_COLOR_SELECTION_TEXT: usize = 10;
pub const IDX_COLOR_KNOB_FACE: usize = 11;
pub const IDX_COLOR_KEY_WHITE: usize = 12;
pub const IDX_COLOR_KEY_BLACK: usize = 13;
pub const IDX_COLOR_METER_LOW: usize = 14;
pub const IDX_COLOR_METER_HOT: usize = 15;
pub const IDX_COLOR_DANGER: usize = 16;
pub const IDX_COLOR_DISABLED: usize = 17;
pub const N_COLOR: usize = 18;

pub const IDX_PX_FONT_SIZE: usize = 0;
pub const IDX_PX_FONT_SMALL: usize = 1;
pub const IDX_PX_FONT_TITLE: usize = 2;
pub const IDX_PX_PANEL_PADDING: usize = 3;
pub const IDX_PX_PANEL_GAP: usize = 4;
pub const IDX_PX_PANEL_RADIUS: usize = 5;
pub const IDX_PX_CONTROL_RADIUS: usize = 6;
pub const IDX_PX_BORDER_WIDTH: usize = 7;
pub const IDX_PX_KNOB_DIAMETER: usize = 8;
pub const IDX_PX_MACRO_DIAMETER: usize = 9;
pub const IDX_PX_KEYBOARD_HEIGHT: usize = 10;
pub const IDX_PX_SIDEBAR_WIDTH: usize = 11;
pub const IDX_PX_HEADER_HEIGHT: usize = 12;
pub const IDX_PX_CONTROL_HEIGHT: usize = 13;
pub const N_PX: usize = 14;

pub const IDX_IV_GLOW: usize = 0;
pub const IDX_IV_SHADOW: usize = 1;
pub const IDX_IV_WAVEFORM_OPACITY: usize = 2;
pub const N_INTERVAL: usize = 3;

pub const IDX_ENUM_MATERIAL: usize = 0;
pub const IDX_ENUM_KNOB_STYLE: usize = 1;
pub const IDX_ENUM_WAVEFORM_STYLE: usize = 2;
pub const IDX_ENUM_METER_STYLE: usize = 3;
pub const N_ENUM: usize = 4;

pub const IDX_FONT_FAMILY: usize = 0;
pub const IDX_FONT_NUMERIC: usize = 1;
pub const N_FONT: usize = 2;