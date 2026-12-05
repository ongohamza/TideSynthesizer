//! Layout anchors that are not theme tokens.
//!
//! Colors and themeable sizes live in `theme::Palette` (derived from the
//! committed or previewed theme). These anchors are chrome measurements the
//! 45-token schema does not cover: navigation strip, browser strip, footer and
//! the outer window gap.

// Layout anchors from UI_SPEC (logical pixels). Reserved for prompt 03/04
// chrome work; the current shell sizes these regions from the palette.
#[allow(dead_code)]
pub const NAV_H: f32 = 36.0;
#[allow(dead_code)]
pub const BROWSER_H: f32 = 44.0;
#[allow(dead_code)]
pub const FOOTER_H: f32 = 28.0;
#[allow(dead_code)]
pub const OUTER_GAP: f32 = 12.0;
#[allow(dead_code)]
pub const THUMB: u16 = 12;