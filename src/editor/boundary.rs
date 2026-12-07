//! The GUI mutation boundary.
//!
//! `ParamBoundary` is the single seam through which the editor could ever touch
//! host parameters. In prompt 01 no musical control calls it (all are inert), so
//! the production `HostBoundary` is wired but unused by the view, and the test
//! spy proves the seam stays silent. Keeping it behind a trait lets the
//! acceptance tests instrument the boundary without a real host.

use super::param_key::ParamKey;
use crate::Controls;
use nice_plug::context::gui::GuiContext;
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

    /// Resolve ANY host param (float/bool/enum/int) by stable ID via the param
    /// map. Covers all live controls, not just floats (Prompt 17 sweep).
    fn resolve_ptr(&self, id: &str) -> Option<nice_plug::params::internals::ParamPtr> {
        use nice_plug::params::Params;
        self.controls.param_map().into_iter().find(|(i, _, _)| i == id).map(|(_, ptr, _)| ptr)
    }
}

impl ParamBoundary for HostBoundary {
    fn begin(&self, id: &str) {
        if let Some(p) = self.resolve_ptr(id) {
            unsafe { self.context.raw_begin_set_parameter(p) };
        }
    }
    fn set_normalized(&self, id: &str, value: f32) {
        if let Some(p) = self.resolve_ptr(id) {
            unsafe { self.context.raw_set_parameter_normalized(p, value) };
        }
    }
    fn end(&self, id: &str) {
        if let Some(p) = self.resolve_ptr(id) {
            unsafe { self.context.raw_end_set_parameter(p) };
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