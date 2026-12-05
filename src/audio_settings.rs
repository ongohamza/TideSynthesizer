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
        }
    }

    /// Pull the latest immutable status (called on poll; never waits).
    pub fn poll(&mut self) {
        self.status = self.control.status();
    }

    fn next_op(&mut self) -> u64 {
        self.op_id += 1;
        self.op_id
    }

    pub fn refresh(&mut self) {
        let op = self.next_op();
        let _ = self.control.request(AudioRequest::Refresh(op));
    }

    pub fn apply(&mut self) {
        let id = self.next_op();
        let _ = self.control.request(AudioRequest::Apply {
            id,
            draft: self.draft.clone(),
        });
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

    /// Buffer duration in ms: `1000 * frames / actual_sample_rate`. This is the
    /// buffer duration, NOT end-to-end or round-trip latency.
    pub fn buffer_duration_ms(&self) -> Option<f32> {
        let frames = self
            .status
            .observed
            .latest
            .max(self.status.active.as_ref().and_then(|a| a.reported_frames.map(|f| f as u64)).unwrap_or(0));
        if frames == 0 {
            return None;
        }
        let rate = self
            .status
            .active
            .as_ref()
            .map(|a| a.sample_rate)
            .unwrap_or(48000);
        Some(1000.0 * frames as f32 / rate as f32)
    }

    /// True while an Apply is in flight (the UI stops accepting audition notes).
    pub fn applying(&self) -> bool {
        self.status.phase == nice_plug::wrapper::standalone::controller::AudioPhase::Applying
    }
}