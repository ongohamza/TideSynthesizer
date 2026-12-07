//! The GUI mutation boundary.
//!
//! `ParamBoundary` is the single seam through which the editor could ever touch
//! host parameters. In prompt 01 no musical control calls it (all are inert), so
//! the production `HostBoundary` is wired but unused by the view, and the test
//! spy proves the seam stays silent. Keeping it behind a trait lets the
//! acceptance tests instrument the boundary without a real host.

use super::param_key::ParamKey;
use crate::Controls;
use nice_plug::params::FloatParam;
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::ParamSetter;
use std::sync::Arc;

/// The seam between the editor GUI and host parameter automation.
#[allow(dead_code)]
pub trait ParamBoundary: Send + Sync {
    /// Begin an automation gesture for `id`.
    fn begin(&self, id: &str);
    /// Set `id` to a normalized value.
    fn set_normalized(&self, id: &str, value: f32);
    /// End the automation gesture for `id`.
    fn end(&self, id: &str);
}

/// Production boundary backed by the host `GuiContext`. Only the original five
/// parameters are resolvable; everything else is a no-op (they are inert).
#[allow(dead_code)]
pub struct HostBoundary {
    context: GuiContext,
    controls: Arc<Controls>,
}

impl HostBoundary {
    pub fn new(context: GuiContext, controls: Arc<Controls>) -> Self {
        Self {
            context,
            controls,
        }
    }

    fn resolve(&self, id: &str) -> Option<ParamKey> {
        match id {
            "shape" => Some(ParamKey::Shape),
            "attack" => Some(ParamKey::Attack),
            "release" => Some(ParamKey::Release),
            "tone" => Some(ParamKey::Cutoff),
            "level" => Some(ParamKey::Master),
            _ => None,
        }
    }

    /// Resolve any continuous host float param by stable ID (Prompt 17 extends
    /// the seam beyond the original five to all live float controls).
    fn resolve_float(&self, id: &str) -> Option<&FloatParam> {
        let c = &self.controls;
        Some(match id {
            "shape" => &c.shape, "attack" => &c.attack, "release" => &c.release,
            "tone" => &c.tone, "level" => &c.level, "env_decay" => &c.env_decay,
            "env_sustain" => &c.env_sustain, "filter_resonance" => &c.filter_resonance,
            "filter_drive" => &c.filter_drive, "filter_mix" => &c.filter_mix,
            "lfo_hz" => &c.lfo_hz, "lfo_phase" => &c.lfo_phase, "lfo_smooth" => &c.lfo_smooth,
            "a_warp" => &c.a_warp, "a_gain" => &c.a_gain, "b_warp" => &c.b_warp, "b_gain" => &c.b_gain,
            "chorus_rate" => &c.chorus_rate, "chorus_depth" => &c.chorus_depth, "chorus_mix" => &c.chorus_mix,
            "delay_time" => &c.delay_time, "delay_feedback" => &c.delay_feedback, "delay_mix" => &c.delay_mix,
            "reverb_size" => &c.reverb_size, "reverb_damp" => &c.reverb_damp, "reverb_mix" => &c.reverb_mix,
            "macro_motion" => &c.macro_motion, "macro_tone" => &c.macro_tone,
            "macro_space" => &c.macro_space, "macro_texture" => &c.macro_texture,
            _ => return None,
        })
    }
}

impl ParamBoundary for HostBoundary {
    fn begin(&self, id: &str) {
        if let Some(f) = self.resolve_float(id) {
            let setter: ParamSetter<'_> = self.context.param_setter();
            setter.begin_set_parameter(f);
        }
    }
    fn set_normalized(&self, id: &str, value: f32) {
        if let Some(f) = self.resolve_float(id) {
            let setter: ParamSetter<'_> = self.context.param_setter();
            setter.set_parameter_normalized(f, value);
        }
    }
    fn end(&self, id: &str) {
        if let Some(f) = self.resolve_float(id) {
            let setter: ParamSetter<'_> = self.context.param_setter();
            setter.end_set_parameter(f);
        }
    }
}

/// Boundary that records nothing and mutates nothing (preview / fallback).
#[derive(Default)]
pub struct NullBoundary;

impl ParamBoundary for NullBoundary {
    fn begin(&self, _id: &str) {}
    fn set_normalized(&self, _id: &str, _value: f32) {}
    fn end(&self, _id: &str) {}
}