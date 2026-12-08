//! Immutable engine-facing patch snapshot (Serum-2 parity P2a).
//!
//! `RenderPatch` is built off-RT from a [`PatchV2`] and swapped into the engine
//! via a shared [`arc_swap::ArcSwap`]. The audio path reads it with narrow-scope
//! `load()` guards (debt-based readers: no Arc clone, no value dealloc on the
//! RT thread). Writers `store()` off-RT only. In P2a the engine consumes
//! `tempo_fallback` (transport-tempo fallback); `lfo_curve`/`bank_id`/`content`
//! are carried for P3+ and are not read on the RT path yet.

use std::sync::Arc;

use crate::patch::{ContentRefs, PatchV2, SEED_BANK};

#[derive(Debug, Clone)]
pub struct RenderPatch {
    /// Internal tempo used when the host provides no transport tempo.
    pub tempo_fallback: f32,
    /// Custom LFO curve (P5 wires it; carried immutably here).
    pub lfo_curve: Arc<[(f32, f32)]>,
    /// Bank identity (P3 resolves wavetable content from it).
    pub bank_id: String,
    /// Runtime content path references (P2b registry resolves them).
    pub content: ContentRefs,
}

impl Default for RenderPatch {
    fn default() -> Self {
        Self {
            tempo_fallback: 120.0,
            lfo_curve: Arc::from([]),
            bank_id: SEED_BANK.into(),
            content: ContentRefs::default(),
        }
    }
}

impl RenderPatch {
    /// Build an immutable snapshot from a v2 patch (off-RT).
    pub fn from_v2(p: &PatchV2) -> Arc<Self> {
        Arc::new(Self {
            tempo_fallback: p.params.tempo_fallback,
            lfo_curve: Arc::from(p.lfo_curve.as_slice()),
            bank_id: p.bank_id.clone(),
            content: p.content.clone(),
        })
    }

    /// Build from the persisted non-param document (off-RT state restore).
    pub fn from_doc(d: &crate::patch::PatchDoc) -> Arc<Self> {
        Arc::new(Self {
            tempo_fallback: d.tempo_fallback,
            lfo_curve: Arc::from(d.lfo_curve.as_slice()),
            bank_id: d.bank_id.clone(),
            content: d.content.clone(),
        })
    }
}
