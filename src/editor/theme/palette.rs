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
    pub shadow: f32,
    pub waveform_opacity: f32,
    pub material: &'static str,
    pub knob_style: &'static str,
    pub waveform_style: &'static str,
    pub meter_style: &'static str,
    pub font_family: &'static str,
    pub numeric_font_family: &'static str,
}

impl Palette {
    pub fn from_theme(theme: &CompiledTheme) -> Self {
        let c = &theme.color;
        let p = &theme.px;
        let i = &theme.interval;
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