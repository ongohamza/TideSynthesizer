//! Paint/layout palette derived from a [`CompiledTheme`].
//!
//! Widgets read colors and sizes from this struct instead of hardcoded
//! constants, so scene/theme changes restyle the native shell without touching
//! audio state. `Copy` so elements can own a clone cheaply.

use super::compile::{CompiledTheme, builtin};
use super::tokens;
use super::super::model::SceneId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: u32,
    pub panel: u32,
    pub raised: u32,
    pub display: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub mod_accent: u32,
    pub selection: u32,
    pub selection_text: u32,
    pub knob_face: u32,
    pub key_white: u32,
    pub key_black: u32,
    pub meter_low: u32,
    pub meter_hot: u32,
    pub danger: u32,
    pub disabled: u32,
    /// Contrast-checked ink for primary text drawn ON the display well. Derived
    /// (not a CSS token): some themes pair a dark well with dark page text, which
    /// would be unreadable; this picks the first candidate meeting WCAG 4.5.
    pub display_text: u32,
    /// Contrast-checked secondary ink for the display well (WCAG 3.0).
    pub display_muted: u32,
    pub font_size: f32,
    pub font_small: f32,
    pub font_title: f32,
    pub panel_padding: f32,
    pub panel_gap: f32,
    pub panel_radius: f32,
    pub control_radius: f32,
    pub border_width: f32,
    pub knob_diameter: f32,
    pub macro_diameter: f32,
    pub keyboard_height: f32,
    pub sidebar_width: f32,
    pub header_height: f32,
    pub control_height: f32,
    pub glow: f32,
    /// Global UI scale multiplier (auto-fit + user zoom). Scales density tokens.
    pub scale: f32,
    pub shadow: f32,
    pub waveform_opacity: f32,
    pub material: &'static str,
    pub knob_style: &'static str,
    pub waveform_style: &'static str,
    pub meter_style: &'static str,
    pub font_family: &'static str,
    pub numeric_font_family: &'static str,
}

/// sRGB byte channel -> linear light (for WCAG relative luminance).
fn channel_linear(v: u32) -> f32 {
    let c = (v & 0xff) as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(color: u32) -> f32 {
    0.2126 * channel_linear(color >> 24)
        + 0.7152 * channel_linear(color >> 16)
        + 0.0722 * channel_linear(color >> 8)
}

/// WCAG contrast ratio between two packed 0xRRGGBBAA colors (1.0 ..= 21.0).
pub fn wcag_contrast(a: u32, b: u32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// First candidate meeting `min` contrast against `fill`; last candidate as a
/// guaranteed-direction fallback. Keeps text readable on any well fill.
fn pick_readable(fill: u32, candidates: &[u32], min: f32) -> u32 {
    candidates
        .iter()
        .copied()
        .find(|&c| wcag_contrast(fill, c) >= min)
        .unwrap_or(candidates[candidates.len() - 1])
}

/// Keep `preferred` on the display well only if it is readable there; otherwise
/// fall back to the derived contrast-checked display ink.
pub fn readable_on_display(p: &Palette, preferred: u32) -> u32 {
    if wcag_contrast(p.display, preferred) >= 4.5 {
        preferred
    } else {
        p.display_text
    }
}

impl Palette {
    pub fn from_theme(theme: &CompiledTheme) -> Self {
        let c = &theme.color;
        let p = &theme.px;
        let i = &theme.interval;
        // Derived well inks: prefer the theme's own text/muted, else a neutral
        // light/dark ink, whichever first clears WCAG against the well fill.
        let display_text = pick_readable(
            c[tokens::IDX_COLOR_DISPLAY],
            &[
                c[tokens::IDX_COLOR_TEXT],
                c[tokens::IDX_COLOR_SELECTION_TEXT],
                0xF5F7FAFF,
                0x101418FF,
            ],
            4.5,
        );
        let display_muted = pick_readable(
            c[tokens::IDX_COLOR_DISPLAY],
            &[
                c[tokens::IDX_COLOR_MUTED],
                c[tokens::IDX_COLOR_DISABLED],
                0x3A4550FF,
                0xC9D2D8FF,
            ],
            3.0,
        );
        Self {
            background: c[tokens::IDX_COLOR_BACKGROUND],
            panel: c[tokens::IDX_COLOR_PANEL],
            raised: c[tokens::IDX_COLOR_RAISED],
            display: c[tokens::IDX_COLOR_DISPLAY],
            border: c[tokens::IDX_COLOR_BORDER],
            text: c[tokens::IDX_COLOR_TEXT],
            muted: c[tokens::IDX_COLOR_MUTED],
            accent: c[tokens::IDX_COLOR_ACCENT],
            mod_accent: c[tokens::IDX_COLOR_MOD_ACCENT],
            selection: c[tokens::IDX_COLOR_SELECTION],
            selection_text: c[tokens::IDX_COLOR_SELECTION_TEXT],
            knob_face: c[tokens::IDX_COLOR_KNOB_FACE],
            key_white: c[tokens::IDX_COLOR_KEY_WHITE],
            key_black: c[tokens::IDX_COLOR_KEY_BLACK],
            meter_low: c[tokens::IDX_COLOR_METER_LOW],
            meter_hot: c[tokens::IDX_COLOR_METER_HOT],
            danger: c[tokens::IDX_COLOR_DANGER],
            disabled: c[tokens::IDX_COLOR_DISABLED],
            display_text,
            display_muted,
            font_size: p[tokens::IDX_PX_FONT_SIZE],
            font_small: p[tokens::IDX_PX_FONT_SMALL],
            font_title: p[tokens::IDX_PX_FONT_TITLE],
            panel_padding: p[tokens::IDX_PX_PANEL_PADDING],
            panel_gap: p[tokens::IDX_PX_PANEL_GAP],
            panel_radius: p[tokens::IDX_PX_PANEL_RADIUS],
            control_radius: p[tokens::IDX_PX_CONTROL_RADIUS],
            border_width: p[tokens::IDX_PX_BORDER_WIDTH],
            knob_diameter: p[tokens::IDX_PX_KNOB_DIAMETER],
            macro_diameter: p[tokens::IDX_PX_MACRO_DIAMETER],
            keyboard_height: p[tokens::IDX_PX_KEYBOARD_HEIGHT],
            sidebar_width: p[tokens::IDX_PX_SIDEBAR_WIDTH],
            header_height: p[tokens::IDX_PX_HEADER_HEIGHT],
            control_height: p[tokens::IDX_PX_CONTROL_HEIGHT],
            glow: i[tokens::IDX_IV_GLOW],
            shadow: i[tokens::IDX_IV_SHADOW],
            waveform_opacity: i[tokens::IDX_IV_WAVEFORM_OPACITY],
            scale: 1.0,
            material: tokens::TOKENS[39]
                .enums
                .get(theme.enumer[tokens::IDX_ENUM_MATERIAL] as usize)
                .copied()
                .unwrap_or("anodized"),
            knob_style: tokens::TOKENS[40]
                .enums
                .get(theme.enumer[tokens::IDX_ENUM_KNOB_STYLE] as usize)
                .copied()
                .unwrap_or("metal"),
            waveform_style: tokens::TOKENS[41]
                .enums
                .get(theme.enumer[tokens::IDX_ENUM_WAVEFORM_STYLE] as usize)
                .copied()
                .unwrap_or("wireframe"),
            meter_style: tokens::TOKENS[42]
                .enums
                .get(theme.enumer[tokens::IDX_ENUM_METER_STYLE] as usize)
                .copied()
                .unwrap_or("segments"),
            font_family: tokens::TOKENS[43]
                .enums
                .get(theme.font[tokens::IDX_FONT_FAMILY] as usize)
                .copied()
                .unwrap_or("Barlow"),
            numeric_font_family: tokens::TOKENS[44]
                .enums
                .get(theme.font[tokens::IDX_FONT_NUMERIC] as usize)
                .copied()
                .unwrap_or("IBM Plex Mono"),
        }
    }

    #[allow(dead_code)]
    pub fn midnight() -> Self {
        Self::from_theme(&builtin(SceneId::MidnightMatrix))
    }
}
impl Palette {
    /// Return a copy with density tokens + fonts multiplied by `s` (optimal resize).
    pub fn scaled(&self, s: f32) -> Palette {
        let mut c = *self;
        c.scale = s;
        c.font_size *= s; c.font_small *= s; c.font_title *= s;
        c.panel_padding *= s; c.panel_gap *= s;
        c.knob_diameter *= s; c.macro_diameter *= s;
        c.keyboard_height *= s; c.sidebar_width *= s;
        c.header_height *= s; c.control_height *= s;
        c
    }
}
