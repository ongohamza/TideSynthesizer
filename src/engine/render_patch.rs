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
    /// Render epoch, ticked once per process_sample. Provides the grace period
    /// for reclamation: a retired snapshot is freed only after ≥2 epochs have
    /// passed (no RT reader can still hold it) AND it is the sole reference.
    epoch: std::sync::atomic::AtomicU64,
    retain: std::sync::Mutex<Vec<Retained>>,
}

struct Retained {
    arc: Arc<RenderPatch>,
    /// Epoch at which this snapshot was superseded (None = current).
    retired: Option<u64>,
}

impl PatchSlot {
    pub fn new(rp: Arc<RenderPatch>) -> Self {
        let ptr = Arc::as_ptr(&rp) as *mut RenderPatch;
        Self {
            ptr: AtomicPtr::new(ptr),
            epoch: std::sync::atomic::AtomicU64::new(0),
            retain: std::sync::Mutex::new(vec![Retained { arc: rp, retired: None }]),
        }
    }

    /// Advance the render epoch (once per process_sample; RT-safe atomic).
    pub fn tick(&self) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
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
    /// still-valid pointer). Reclaim retired snapshots that are past the epoch
    /// grace period and solely referenced (no RT reader can hold them: readers
    /// only ever load the CURRENT pointer, and a clone lives ≤1 process_sample).
    pub fn store(&self, rp: Arc<RenderPatch>) {
        let p = Arc::as_ptr(&rp) as *mut RenderPatch;
        let e = self.epoch.load(Ordering::Relaxed);
        let mut g = self.retain.lock().unwrap();
        for r in g.iter_mut() {
            if r.retired.is_none() {
                r.retired = Some(e);
            }
        }
        g.push(Retained { arc: rp, retired: None });
        self.ptr.store(p, Ordering::Release);
        // Reclaim: free retired entries past grace with no other reference.
        g.retain(|r| match r.retired {
            Some(re) if re.saturating_add(2) <= e && Arc::strong_count(&r.arc) == 1 => false,
            _ => true,
        });
    }

    /// Number of retained snapshots (diagnostics/tests; off-RT).
    pub fn retained_len(&self) -> usize {
        self.retain.lock().unwrap().len()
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
