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
}

impl ParamBoundary for HostBoundary {
    fn begin(&self, id: &str) {
        if let Some(key) = self.resolve(id) {
            let setter: ParamSetter<'_> = self.context.param_setter();
            setter.begin_set_parameter(key.resolve(&self.controls));
        }
    }
    fn set_normalized(&self, id: &str, value: f32) {
        if let Some(key) = self.resolve(id) {
            let setter: ParamSetter<'_> = self.context.param_setter();
            setter.set_parameter_normalized(key.resolve(&self.controls), value);
        }
    }
    fn end(&self, id: &str) {
        if let Some(key) = self.resolve(id) {
            let setter: ParamSetter<'_> = self.context.param_setter();
            setter.end_set_parameter(key.resolve(&self.controls));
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