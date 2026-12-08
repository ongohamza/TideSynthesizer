//! Immutable engine-facing patch snapshot (Serum-2 parity P2a).
//!
//! `RenderPatch` is built off-RT from a [`PatchV2`] / [`crate::patch::PatchDoc`]
//! and swapped into the engine via a shared [`PatchSlot`]. The audio path reads
//! it with a narrow-scope `load()` (an Arc clone that is never the last ref, so
//! its drop never deallocates on the RT thread). Writers `store()` off-RT only.
//! In P2a the engine consumes `tempo_fallback` (transport-tempo fallback);
//! `lfo_curve`/`bank_id`/`content` are carried for P3+ and not read on RT yet.

use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::patch::{ContentRefs, PatchV2, SEED_BANK};

/// RT-safe immutable snapshot slot. Writers `store()` off-RT; readers `load()`
/// lock-free on the audio thread. Every stored snapshot is RETAINED for the
/// slot's lifetime, so a reader's Arc clone is never the last reference and its
/// drop never deallocates on the RT thread (zero heap ops under churn). Retired
/// snapshots are freed only when the slot drops (off-RT teardown). Preset swaps
/// are user-driven and infrequent, so retention is bounded by the session's
/// swap count (each snapshot is tiny). This replaces arc_swap, whose debt-based
/// readers reclaim retired values on the reader thread (measured RT deallocs).
pub struct PatchSlot {
    ptr: AtomicPtr<RenderPatch>,
    retain: std::sync::Mutex<Vec<Arc<RenderPatch>>>,
}

impl PatchSlot {
    pub fn new(rp: Arc<RenderPatch>) -> Self {
        let ptr = Arc::as_ptr(&rp) as *mut RenderPatch;
        Self { ptr: AtomicPtr::new(ptr), retain: std::sync::Mutex::new(vec![rp]) }
    }

    /// RT read: clone the current snapshot Arc (atomic increment). The retention
    /// list always holds a reference, so this clone's drop is never the last
    /// ref → no deallocation on the RT thread. No lock, no allocation.
    pub fn load(&self) -> Arc<RenderPatch> {
        let p = self.ptr.load(Ordering::Acquire);
        // SAFETY: `p` is a live `Arc<RenderPatch>` pointer retained in `retain`
        // for the entire lifetime of `self`; it is never freed while `self`
        // lives. Incrementing then reconstructing mirrors `Arc::clone`.
        unsafe {
            Arc::increment_strong_count(p);
            Arc::from_raw(p)
        }
    }

    /// Off-RT swap: retain the new Arc FIRST, then publish its pointer. Retain
    /// -then-publish is panic-safe (a panic before publish leaves the old,
    /// still-valid pointer) and is the required order for any future off-RT
    /// grace-period reclamation. Previously stored snapshots stay alive for the
    /// slot's lifetime; they are freed only on slot drop (off-RT teardown).
    /// NOTE(P2b): retention is unbounded under automated preset cycling — add
    /// off-RT grace-period reclamation before content refs enlarge snapshots.
    pub fn store(&self, rp: Arc<RenderPatch>) {
        let p = Arc::as_ptr(&rp) as *mut RenderPatch;
        self.retain.lock().unwrap().push(rp);
        self.ptr.store(p, Ordering::Release);
    }
}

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
