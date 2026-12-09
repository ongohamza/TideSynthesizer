//! Immutable engine-facing patch snapshot (Serum-2 parity P2a/P2b).
//!
//! `RenderPatch` is built off-RT from a [`PatchV2`] / [`crate::patch::PatchDoc`]
//! and swapped into the engine via a shared [`PatchSlot`]. The audio path reads
//! it with a narrow-scope `load()` (an Arc clone dropped within one
//! process_sample). Writers `store()` off-RT only. In P2a the engine consumes
//! `tempo_fallback`; `lfo_curve`/`bank_id`/`content` are carried for P3+.

use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::patch::{ContentRefs, EnvParams, LfoParams, PatchV2, Route, SEED_BANK};

/// RT-safe immutable snapshot slot. Writers `store()` off-RT; readers `load()`
/// lock-free on the audio thread.
///
/// # Reclamation (epoch grace)
/// Every published snapshot is retained. `tick()` advances a render epoch once
/// per process_sample. `store()` marks the superseded snapshot retired at the
/// current epoch and reclaims retired snapshots only when BOTH:
/// (a) `retired_epoch + 2 <= current_epoch` — at least two render epochs have
///     passed, so any reader that loaded it before retirement has completed its
///     sample and dropped its clone; and (b) `Arc::strong_count == 1` — only the
///     retention list holds it. The CURRENT snapshot (`retired: None`) is never
///     reclaimed. This bounds retention under automated preset cycling.
///
/// # `load()` thread contract
/// `load()` must run on the ticking render thread (or while no ticks/stores
/// occur). It clones the CURRENT pointer's Arc; because the current snapshot is
/// never reclaimed and a clone is dropped within one sample, the increment can
/// never race a free. Off-RT callers (GUI/state) must use `store()`/`retained_len()`
/// only, not `load()` during rendering. This replaces arc_swap, whose debt-based
/// readers reclaimed retired values on the reader thread (measured RT deallocs).
pub struct PatchSlot {
    ptr: AtomicPtr<RenderPatch>,
    /// Render epoch, ticked once per process_sample (grace period for reclaim).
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
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }

    /// RT read: clone the CURRENT snapshot Arc (atomic increment), dropped within
    /// one process_sample. No lock, no allocation, and the drop is never the last
    /// ref (retention holds one; the current snapshot is never reclaimed).
    pub fn load(&self) -> Arc<RenderPatch> {
        let p = self.ptr.load(Ordering::Acquire);
        // SAFETY: `p` is the CURRENT published pointer. The current snapshot is
        // retained with `retired: None` and is NEVER reclaimed by `store()`
        // (only retired snapshots past the epoch grace are freed). It stays live
        // until a subsequent `store()` supersedes it, and any reader clone is
        // dropped within one sample — before the +2-epoch grace can elapse. So
        // `p` is a live Arc allocation here; increment+from_raw mirrors Arc::clone.
        // Requires the load() thread contract above (ticking render thread).
        unsafe {
            Arc::increment_strong_count(p);
            Arc::from_raw(p)
        }
    }

    /// Off-RT swap: retain the new Arc FIRST, then publish its pointer (panic
    /// -safe). Reclaim retired snapshots past the epoch grace with no other ref.
    pub fn store(&self, rp: Arc<RenderPatch>) {
        let p = Arc::as_ptr(&rp) as *mut RenderPatch;
        let e = self.epoch.load(Ordering::Acquire);
        let mut g = self.retain.lock().unwrap();
        for r in g.iter_mut() {
            if r.retired.is_none() {
                r.retired = Some(e);
            }
        }
        g.push(Retained { arc: rp, retired: None });
        self.ptr.store(p, Ordering::Release);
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
    /// P5: matrix rows 8..63 (rows 0-7 are host-param-backed).
    pub routes_extra: [Route; 56],
    /// P5: four curved envelopes (ENV1 is the amp envelope host params).
    pub envs: [EnvParams; 4],
    /// P5: ten LFOs (LFO1 is the host-param LFO).
    pub lfos: [LfoParams; 10],
    /// P7: ordered FX rack configuration (engine rebuilds rack state off-RT).
    pub fx_rack: Arc<[crate::fx::FxUnitConfig]>,
}

/// Copy up to 56 extra matrix routes from a patch-state Vec into a fixed array.
fn extra_routes(v: &[Route]) -> [Route; 56] {
    let mut a = [Route::default(); 56];
    for (i, r) in v.iter().take(56).enumerate() {
        a[i] = *r;
    }
    a
}

impl Default for RenderPatch {
    fn default() -> Self {
        Self {
            tempo_fallback: 120.0,
            lfo_curve: Arc::from([]),
            bank_id: SEED_BANK.into(),
            content: ContentRefs::default(),
            routes_extra: [Route::default(); 56],
            envs: [EnvParams::default(); 4],
            lfos: [LfoParams::default(); 10],
            fx_rack: Arc::from([]),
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
            routes_extra: extra_routes(&p.modules.routes_extra),
            envs: p.modules.envs,
            lfos: p.modules.lfos,
            fx_rack: Arc::from(p.modules.fx_rack.as_slice()),
        })
    }

    /// Build from the persisted non-param document (off-RT state restore).
    pub fn from_doc(d: &crate::patch::PatchDoc) -> Arc<Self> {
        Arc::new(Self {
            tempo_fallback: d.tempo_fallback,
            lfo_curve: Arc::from(d.lfo_curve.as_slice()),
            bank_id: d.bank_id.clone(),
            content: d.content.clone(),
            routes_extra: extra_routes(&d.modules.routes_extra),
            envs: d.modules.envs,
            lfos: d.modules.lfos,
            fx_rack: Arc::from(d.modules.fx_rack.as_slice()),
        })
    }
}
