//! Engine mode state machine + latency + offline policy (Prompt 20).
//!
//! Fast = same Engine in-process, no IPC latency. Protected = one helper/instance,
//! same DSP, fixed pipeline latency L reported SEPARATELY from intrinsic D.
//! Requested vs active vs pending-restart; apply only at a quiescent lifecycle
//! boundary; latency fixed during activation. Missing helper/protocol failure =>
//! unavailable + explicit Fast selection (never a silent switch). User preference
//! persists OUTSIDE the sound patch.

use super::pipeline_latency;
use super::transport::Counters;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineMode { Fast, Protected }

/// Intrinsic DSP latency D (samples): the constant drive bypass delay declared at
/// activation. The oversampled drive path's fractional group delay is documented
/// separately (P09); D is the common aligned delay reported to the host.
pub const INTRINSIC_D: u32 = 1;

#[derive(Debug, Clone)]
pub struct ModeState {
    pub requested: EngineMode,
    pub active: EngineMode,
    pub pending_restart: bool,
    pub helper_available: bool,
    pub helper_version: u32,
    pub max_callback: u32,
    pub counters: Counters,
    /// True while processing is active; latency must not change mid-activation.
    pub activated: bool,
}

impl ModeState {
    pub fn new(max_callback: u32, helper_available: bool, helper_version: u32) -> Self {
        Self {
            requested: EngineMode::Fast,
            active: EngineMode::Fast,
            pending_restart: false,
            helper_available,
            helper_version,
            max_callback,
            counters: Counters::default(),
            activated: false,
        }
    }

    /// Declared latency for the ACTIVE mode (fixed during activation).
    pub fn active_latency(&self) -> u32 {
        match self.active {
            EngineMode::Fast => INTRINSIC_D,
            EngineMode::Protected => INTRINSIC_D + pipeline_latency(self.max_callback),
        }
    }

    /// Pipeline L component (0 for Fast).
    pub fn pipeline_l(&self) -> u32 {
        match self.active {
            EngineMode::Fast => 0,
            EngineMode::Protected => pipeline_latency(self.max_callback),
        }
    }

    /// Request a mode. If it differs from active, mark pending restart. Protected
    /// with no helper => unavailable; request is rejected (stay Fast, explicit).
    pub fn request(&mut self, mode: EngineMode) -> Result<(), &'static str> {
        if mode == EngineMode::Protected && !self.helper_available {
            return Err("Protected unavailable: helper missing/protocol failure; select Fast");
        }
        self.requested = mode;
        self.pending_restart = mode != self.active;
        Ok(())
    }

    /// Apply the requested mode at a QUIESCENT boundary (not during activation).
    /// Returns the new declared latency. Transient notes/tails reset is documented
    /// by the caller; patch/host params/theme/device are preserved.
    pub fn apply_quiescent(&mut self) -> Result<u32, &'static str> {
        if self.activated {
            return Err("cannot switch mode during active processing; defer to restart");
        }
        if self.requested == EngineMode::Protected && !self.helper_available {
            self.requested = EngineMode::Fast;
            self.pending_restart = false;
            return Err("Protected unavailable; reverted to Fast");
        }
        self.active = self.requested;
        self.pending_restart = false;
        Ok(self.active_latency())
    }

    pub fn set_activated(&mut self, on: bool) { self.activated = on; }

    /// Supervisor observes a helper fault: invalidate generation, retain patch,
    /// counters accumulate; restart only on a safe lifecycle (off-RT).
    pub fn note_fault(&mut self) {
        self.counters.misses += 1;
    }
}

/// Offline rendering policy. The pinned framework does not expose a CLAP render
/// mode flag in `Transport`; therefore Protected cannot verify a quiescent
/// offline transition. The honest policy: offline export uses the SAME in-process
/// Engine (Fast core) with a preallocated compensating delay equal to the declared
/// L, preserving the declared latency, OR requires explicit Fast before export.
/// This delay line provides the compensation when offline in-process is chosen.
pub struct OfflineCompensation {
    line_l: Vec<f32>,
    line_r: Vec<f32>,
    idx: usize,
    delay: usize,
}

impl OfflineCompensation {
    pub fn new(latency_l: u32) -> Self {
        let d = latency_l as usize;
        Self { line_l: vec![0.0; d + 1], line_r: vec![0.0; d + 1], idx: 0, delay: d }
    }
    /// Push a source frame, return the frame delayed by exactly L (compensation).
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.delay == 0 { return (l, r); }
        let n = self.line_l.len();
        let read = (self.idx + n - self.delay) % n;
        let ol = self.line_l[read];
        let or = self.line_r[read];
        self.line_l[self.idx] = l;
        self.line_r[self.idx] = r;
        self.idx = (self.idx + 1) % n;
        (ol, or)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_default_no_ipc_latency() {
        let m = ModeState::new(512, true, 1);
        assert_eq!(m.active, EngineMode::Fast);
        assert_eq!(m.active_latency(), INTRINSIC_D);
        assert_eq!(m.pipeline_l(), 0);
    }

    #[test]
    fn protected_adds_pipeline_latency_separate_from_d() {
        let mut m = ModeState::new(512, true, 1);
        m.request(EngineMode::Protected).unwrap();
        assert!(m.pending_restart);
        let lat = m.apply_quiescent().unwrap();
        assert_eq!(m.active, EngineMode::Protected);
        assert_eq!(lat, INTRINSIC_D + 1088);
        assert_eq!(m.pipeline_l(), 1088);
    }

    #[test]
    fn missing_helper_rejects_protected_offers_fast() {
        let mut m = ModeState::new(512, false, 0);
        assert!(m.request(EngineMode::Protected).is_err());
        assert_eq!(m.requested, EngineMode::Fast);
        assert!(!m.pending_restart);
    }

    #[test]
    fn cannot_switch_during_activation() {
        let mut m = ModeState::new(512, true, 1);
        m.request(EngineMode::Protected).unwrap();
        m.set_activated(true);
        assert!(m.apply_quiescent().is_err());
        assert_eq!(m.active, EngineMode::Fast); // unchanged
        m.set_activated(false);
        assert!(m.apply_quiescent().is_ok());
        assert_eq!(m.active, EngineMode::Protected);
    }

    #[test]
    fn latency_fixed_during_activation() {
        let mut m = ModeState::new(512, true, 1);
        m.apply_quiescent().unwrap();
        m.set_activated(true);
        let before = m.active_latency();
        m.request(EngineMode::Protected).unwrap(); // pending only
        assert_eq!(m.active_latency(), before); // active latency unchanged
        assert!(m.pending_restart);
    }

    #[test]
    fn offline_compensation_exact_latency_alignment() {
        let l = 1088usize;
        let mut c = OfflineCompensation::new(l as u32);
        // impulse at source 0 must emerge at delivery L
        let mut out = Vec::new();
        for i in 0..(l + 10) {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (ol, _) = c.process(inp, inp);
            out.push(ol);
        }
        assert!(out[..l].iter().all(|&x| x == 0.0));
        assert!((out[l] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn preference_is_separate_from_patch() {
        // mode preference serializes independently; a sound patch never carries it
        let m = ModeState::new(512, true, 1);
        let pref = format!("{:?}", m.requested);
        assert!(pref.contains("Fast"));
        let patch = crate::patch::Patch::default();
        let j = patch.to_json();
        assert!(!j.contains("Protected") && !j.contains("engine_mode"));
    }
}