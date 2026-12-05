//! Typed parameter bindings for the Tide editor.
//!
//! Replaces fragile visual-index bindings (`Adjust(usize, f32)`) with a typed
//! key. UI order never determines parameter identity: each key resolves to the
//! real parameter through [`resolver`].

use super::Controls;
use nice_plug::prelude::FloatParam;

/// Stable identifier for every parameter the editor can bind to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamKey {
    /// Existing "shape" (Wavetable position) parameter.
    Shape,
    /// Existing "attack" parameter.
    Attack,
    /// Existing "release" parameter.
    Release,
    /// Existing "tone" (Low-pass cutoff) parameter.
    Cutoff,
    /// Existing "level" (Master level) parameter.
    Master,
}

/// Display metadata for a parameter: short label, unit, and a formatter for
/// the physical value shown on hover/readout.
pub struct ParamMeta {
    pub label: &'static str,
    /// Format the physical value for the readout.
    pub format: fn(f32) -> String,
}

impl ParamKey {
    /// The stable, short ID used for host/serialization purposes.
    #[allow(dead_code)]
    pub fn id(self) -> &'static str {
        match self {
            ParamKey::Shape => "shape",
            ParamKey::Attack => "attack",
            ParamKey::Release => "release",
            ParamKey::Cutoff => "tone",
            ParamKey::Master => "level",
        }
    }

    /// Human-facing label and unit for the control.
    pub fn meta(self) -> ParamMeta {
        match self {
            ParamKey::Shape => ParamMeta {
                label: "Position",
                format: |v| format!("{:.0}%", v * 100.),
            },
            ParamKey::Attack => ParamMeta {
                label: "Attack",
                format: |v| format!("{:.0} ms", v),
            },
            ParamKey::Release => ParamMeta {
                label: "Release",
                format: |v| format!("{:.0} ms", v),
            },
            ParamKey::Cutoff => ParamMeta {
                label: "Cutoff",
                format: |v| format!("{:.2} kHz", v / 1000.),
            },
            ParamKey::Master => ParamMeta {
                label: "Level",
                format: |v| format!("{:.0}%", v * 100.),
            },
        }
    }

    /// Resolve this key to the real parameter in the controls struct.
    pub fn resolve<'a>(self, controls: &'a Controls) -> &'a FloatParam {
        match self {
            ParamKey::Shape => &controls.shape,
            ParamKey::Attack => &controls.attack,
            ParamKey::Release => &controls.release,
            ParamKey::Cutoff => &controls.tone,
            ParamKey::Master => &controls.level,
        }
    }
}

/// All keys in UI order. The order of this list is the order of the controls
/// shown in the panel, but it never determines identity.
pub const UI_ORDER: [ParamKey; 5] = [
    ParamKey::Shape,
    ParamKey::Attack,
    ParamKey::Release,
    ParamKey::Cutoff,
    ParamKey::Master,
];
