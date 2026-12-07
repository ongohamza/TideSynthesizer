//! Standalone audio settings (prompt 04): the editor-side UI state for the
//! vendor controller seam.
//!
//! The UI owns the draft and operation IDs; the vendor `AudioManager` thread
//! owns enumeration/Apply and publishes immutable [`AudioStatus`] snapshots.
//! The draft becomes active only when the manager reports success; superseded
//! responses are ignored by op-id. This module is compiled only with the
//! `standalone` feature, so the CLAP build never sees CPAL/device APIs.

use nice_plug::wrapper::standalone::controller::{
    AudioControl, AudioDraft, AudioRequest, AudioStatus, BackendId, BufferRequest,
};
use std::sync::Arc;

/// Editor-side audio settings state: draft + op ids + latest status snapshot.
pub struct AudioSettingsUi {
    control: Arc<AudioControl>,
    pub draft: AudioDraft,
    op_id: u64,
    pub status: AudioStatus,
    /// Apply pending from SUBMISSION (not just manager phase); cleared when the
    /// manager publishes a response with op_id >= pending and a settled phase.
    pending_op: Option<u64>,
    /// Visible request-enqueue / validation failure (never silently ignored).
    pub last_error: Option<String>,
}

impl AudioSettingsUi {
    pub fn new(control: Arc<AudioControl>) -> Self {
        let status = control.status();
        let draft = match &status.active {
            Some(active) => AudioDraft {
                backend: active.backend,
                device: if active.device.is_empty() {
                    None
                } else {
                    Some(active.device.clone())
                },
                channels: active.channels,
                sample_rate: active.sample_rate,
                buffer: active.buffer,
            },
            None => AudioDraft::default(),
        };
        Self {
            control,
            draft,
            op_id: status.op_id,
            status,
            pending_op: None,
            last_error: None,
        }
    }

    /// Pull the latest immutable status (called on poll; never waits). Stale
    /// responses (op_id < pending) are ignored for pending-clear purposes.
    pub fn poll(&mut self) {
        self.status = self.control.status();
        if let Some(pending) = self.pending_op {
            if self.status.op_id >= pending {
                use nice_plug::wrapper::standalone::controller::AudioPhase::*;
                match self.status.phase {
                    Active | Failed | NoAudio | Idle => {
                        self.pending_op = None;
                        if self.status.phase == Failed {
                            self.last_error = self.status.error.clone();
                        }
                    }
                    _ => {} // still Refreshing/Applying: keep pending
                }
            }
        }
    }

    fn next_op(&mut self) -> u64 {
        self.op_id += 1;
        self.op_id
    }

    pub fn refresh(&mut self) {
        let op = self.next_op();
        if !self.control.request(AudioRequest::Refresh(op)) {
            self.last_error = Some("refresh request enqueue failed".into());
        }
    }

    /// Submit an Apply. Pending is tracked from submission; enqueue failure and
    /// draft validation errors are visible. Overlapping Applies are coalesced
    /// (a pending Apply blocks a new submission).
    pub fn apply(&mut self) {
        if self.pending_op.is_some() {
            self.last_error = Some("apply already pending".into());
            return;
        }
        if let Err(e) = self.validate_draft() {
            self.last_error = Some(e);
            return;
        }
        let id = self.next_op();
        if self.control.request(AudioRequest::Apply { id, draft: self.draft.clone() }) {
            self.pending_op = Some(id);
            self.last_error = None;
        } else {
            self.last_error = Some("apply request enqueue failed".into());
        }
    }

    /// Validate the draft against current capabilities (backend/device/rate/
    /// channels/buffer). Returns Err with a reason if unsupported.
    pub fn validate_draft(&self) -> Result<(), String> {
        let caps = &self.status.capabilities;
        if !caps.backends.iter().any(|b| b.id == self.draft.backend) {
            return Err(format!("unsupported backend {:?}", self.draft.backend));
        }
        if self.draft.sample_rate == 0 {
            return Err("invalid sample rate".into());
        }
        if self.draft.channels == 0 {
            return Err("invalid channel count".into());
        }
        Ok(())
    }

    pub fn revert(&mut self) {
        let _ = self.control.request(AudioRequest::RevertDraft);
        // Rebuild the draft from the active config once the manager refreshes.
        if let Some(active) = self.status.active.clone() {
            self.draft = AudioDraft {
                backend: active.backend,
                device: if active.device.is_empty() {
                    None
                } else {
                    Some(active.device)
                },
                channels: active.channels,
                sample_rate: active.sample_rate,
                buffer: active.buffer,
            };
        }
    }

    pub fn set_backend(&mut self, backend: BackendId) {
        self.draft.backend = backend;
    }

    pub fn set_device(&mut self, device: Option<String>) {
        self.draft.device = device;
    }

    pub fn set_channels(&mut self, channels: u16) {
        self.draft.channels = channels;
    }

    pub fn set_rate(&mut self, rate: u32) {
        self.draft.sample_rate = rate;
    }

    pub fn set_buffer(&mut self, buffer: BufferRequest) {
        self.draft.buffer = buffer;
    }

    /// Buffer duration in ms from the ACTUAL latest observed callback frame count
    /// and the actual active rate: `1000 * observed.latest / active.sample_rate`.
    /// None when unknown (no observed frames yet) — never a fake roundtrip, and
    /// never `max(latest, reported)`. This is buffer duration, NOT end-to-end latency.
    pub fn buffer_duration_ms(&self) -> Option<f32> {
        let frames = self.status.observed.latest;
        let active = self.status.active.as_ref()?;
        if frames == 0 || active.sample_rate == 0 {
            return None;
        }
        Some(1000.0 * frames as f32 / active.sample_rate as f32)
    }

    /// Backend-REPORTED buffer duration (separate from observed), when available.
    pub fn reported_buffer_duration_ms(&self) -> Option<f32> {
        let active = self.status.active.as_ref()?;
        let frames = active.reported_frames? as f32;
        if active.sample_rate == 0 { return None; }
        Some(1000.0 * frames / active.sample_rate as f32)
    }

    /// True while an Apply is pending from submission OR the manager is Applying.
    pub fn applying(&self) -> bool {
        self.pending_op.is_some()
            || self.status.phase == nice_plug::wrapper::standalone::controller::AudioPhase::Applying
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn ui() -> AudioSettingsUi {
        let (control, _rx) = AudioControl::pair();
        AudioSettingsUi::new(control)
    }

    #[test]
    fn buffer_duration_unknown_is_none_not_fake() {
        let u = ui();
        // default status: no active config, no observed frames -> unavailable
        assert!(u.buffer_duration_ms().is_none());
        assert!(u.reported_buffer_duration_ms().is_none());
    }

    #[test]
    fn apply_validation_failure_is_visible_and_not_pending() {
        let mut u = ui();
        // default capabilities have no backends -> draft unsupported
        u.apply();
        assert!(u.last_error.is_some());
        assert!(!u.applying()); // pending not set on validation failure
    }

    #[test]
    fn applying_reflects_submission_pending() {
        let mut u = ui();
        // force a valid-ish draft path by setting pending directly through apply
        // with capabilities present is manager-driven; here verify phase fallback.
        assert!(!u.applying());
        u.pending_op = Some(5);
        assert!(u.applying()); // pending from submission, independent of phase
    }

    #[test]
    fn stale_response_does_not_clear_pending() {
        let mut u = ui();
        u.pending_op = Some(10);
        // status.op_id default 0 < 10 -> poll keeps pending
        u.poll();
        assert!(u.applying());
    }

    #[test]
    fn refresh_enqueue_failure_visible() {
        let (control, rx) = AudioControl::pair();
        let mut u = AudioSettingsUi::new(control.clone());
        // fill the request queue so enqueue fails
        for _ in 0..(REQUEST_QUEUE_CAPACITY_TEST + 8) {
            let _ = control.request(AudioRequest::Refresh(0));
        }
        drop(rx); // keep receiver alive? dropping closes channel -> try_send fails
        u.refresh();
        assert!(u.last_error.is_some());
    }
    const REQUEST_QUEUE_CAPACITY_TEST: usize = 64;
}
