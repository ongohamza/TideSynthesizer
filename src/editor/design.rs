//! Midnight Matrix palette and layout tokens.
//!
//! Values mirror `themes/midnight-matrix.css` from the handoff pack so the
//! native shell and the future CSS theme agree on color/material.

pub const BASE: u32 = 0x111526;
pub const SURFACE: u32 = 0x24263d;
pub const RAISED: u32 = 0x30344e;
pub const DISPLAY: u32 = 0x0b1222;
pub const LINE: u32 = 0x535878;
pub const TEXT: u32 = 0xf0f0fa;
pub const MUTED: u32 = 0xb0b4cc;
pub const ACCENT: u32 = 0x39d8ff;
pub const MOD_ACCENT: u32 = 0xef957d;
pub const SELECTION: u32 = 0x58404f;
pub const SELECTION_TEXT: u32 = 0xfff0e9;
pub const KNOB_FACE: u32 = 0x343a51;
pub const WHITE_KEY: u32 = 0xe9eaf1;
pub const BLACK_KEY: u32 = 0x121929;
pub const METER_LOW: u32 = 0x3edaf5;
pub const METER_HOT: u32 = 0xf1af69;
pub const DANGER: u32 = 0xff6f83;
pub const DISABLED: u32 = 0x62667d;
pub const TRACE: u32 = 0x39d8ff;

// Legacy aliases kept for the scope/keyboard code paths.
pub const WHITE: u32 = TEXT;

pub const PAD: u16 = 12;
pub const GAP: u16 = 10;
pub const LABEL: u16 = 13;
pub const THUMB: u16 = 12;

// Layout anchors from UI_SPEC (logical pixels).
pub const HEADER_H: f32 = 58.0;
pub const NAV_H: f32 = 36.0;
pub const BROWSER_H: f32 = 44.0;
pub const KEYBOARD_H: f32 = 112.0;
pub const FOOTER_H: f32 = 28.0;
pub const OUTER_GAP: f32 = 12.0;