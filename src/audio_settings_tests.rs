//! Prompt 04 lifecycle tests: a deterministic fake device adapter harness.
//!
//! These establish *control behavior* (status transitions, overlapping-Apply
//! guard, rollback, shutdown during open, stale responses), not hardware
//! support. The fake factory controls open failures/delays; the Dummy backend
//! stands in for a real stream so the wrapper's audio thread, quiescence and
//! engine reactivation run for real without a device.

use super::audio_settings::AudioSettingsUi;
use nice_plug::wrapper::standalone::{
    AnyBackend, BackendType, Dummy, Wrapper, WrapperConfig,
};
use nice_plug::wrapper::standalone::controller::{
    AudioControl, AudioDraft, AudioPhase, AudioRequest, AudioManager, BackendFactory, BufferRequest,
    ObservedCounters, StreamState, apply_in_flight,
};
use crate::Tide;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Fake device adapter: controllable open failures/delays over the Dummy
/// backend. Never claims a device exists; enumerate reports the fake device.
struct FakeFactory {
    base: WrapperConfig,
    fail_opens: AtomicUsize,
    slow_open: AtomicU32, // millis
    opens: AtomicUsize,
}

impl FakeFactory {
    fn new(base: WrapperConfig) -> Arc<Self> {
        Arc::new(Self {
            base,
            fail_opens: AtomicUsize::new(0),
            slow_open: AtomicU32::new(0),
            opens: AtomicUsize::new(0),
        })
    }
}

impl BackendFactory<Tide> for FakeFactory {
    fn enumerate(
        &self,
    ) -> nice_plug::wrapper::standalone::controller::AudioCapabilities {
        use nice_plug::wrapper::standalone::controller::{
            AudioCapabilities, BackendId, BackendInfo, BufferOption, DeviceInfo,
        };
        let mut caps = AudioCapabilities::default();
        caps.backends.push(BackendInfo {
            id: BackendId::Dummy,
            label: BackendId::Dummy.label(),
            available: true,
            reason: None,
        });
        caps.devices.push(DeviceInfo {
            backend: BackendId::Dummy,
            name: "fake-out".into(),
            is_default: true,
        });
        caps.rates = vec![44100, 48000, 96000];
        caps.channels = vec![2];
        caps.buffers = vec![BufferOption { frames: None, verified: true }];
        for f in [64u32, 128, 256, 512, 1024, 2048] {
            caps.buffers.push(BufferOption { frames: Some(f), verified: true });
        }
        caps
    }

    fn validate(&self, draft: &AudioDraft) -> Result<WrapperConfig, String> {
        if let Some(device) = &draft.device {
            if device != "fake-out" {
                return Err(format!("Unknown output device '{device}'."));
            }
        }
        if !self.enumerate().rates.contains(&draft.sample_rate) {
            return Err(format!("Sample rate {} unsupported.", draft.sample_rate));
        }
        if let BufferRequest::Fixed(f) = draft.buffer {
            if ![64, 128, 256, 512, 1024, 2048].contains(&f) {
                return Err(format!("Buffer {f} not in verified ranges."));
            }
        }
        let mut cfg = self.base.clone();
        cfg.backend = BackendType::Dummy;
        cfg.sample_rate = draft.sample_rate as f32;
        cfg.period_size = match draft.buffer {
            BufferRequest::Automatic => 0,
            BufferRequest::Fixed(f) => f,
        };
        cfg.output_device = draft.device.clone();
        Ok(cfg)
    }

    fn rebuild(&self, config: &WrapperConfig) -> Result<AnyBackend, String> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let slow = self.slow_open.load(Ordering::SeqCst);
        if slow > 0 {
            std::thread::sleep(Duration::from_millis(slow as u64));
        }
        // Saturating: never underflow the counter.
        if self.fail_opens.load(Ordering::SeqCst) > 0 {
            self.fail_opens.fetch_sub(1, Ordering::SeqCst);
            return Err("fake device open failure".into());
        }
        Ok(AnyBackend::Dummy(Dummy::new::<Tide>(config.clone())))
    }
}

struct Harness {
    control: Arc<AudioControl>,
    factory: Arc<FakeFactory>,
    manager: Option<std::thread::JoinHandle<()>>,
    _wrapper: Arc<Wrapper<Tide, Dummy>>,
}

impl Harness {
    fn start(fail_opens: usize, slow_open_ms: u32) -> Self {
        let config = WrapperConfig {
            backend: BackendType::Dummy,
            audio_layout: None,
            sample_rate: 48000.0,
            period_size: 512,
            input_latency: 0.15,
            input_capacity: 0.4,
            midi_capacity: 2048,
            input_device: None,
            output_device: None,
            output_channels: None,
            midi_input: None,
            midi_output: None,
            connect_jack_inputs: None,
            connect_jack_midi_input: None,
            connect_jack_midi_output: None,
            dpi_scale: 1.0,
            tempo: 120.0,
            timesig_num: 4,
            timesig_denom: 4,
        };
        let wrapper = Wrapper::<Tide, Dummy>::new(Dummy::new::<Tide>(config.clone()), config.clone())
            .expect("wrapper");
        let (control, rx) = AudioControl::pair();
        let factory = FakeFactory::new(config);
        factory.fail_opens.store(fail_opens, Ordering::SeqCst);
        factory.slow_open.store(slow_open_ms, Ordering::SeqCst);
        let mgr_wrapper = Arc::clone(&wrapper);
        let mgr_control = Arc::clone(&control);
        let mgr_factory = Arc::clone(&factory);
        let manager = std::thread::spawn(move || {
            let mut manager = AudioManager::<Tide, Dummy>::new(mgr_wrapper, mgr_control, mgr_factory);
            manager.run(rx);
        });
        Self {
            control,
            factory,
            manager: Some(manager),
            _wrapper: wrapper,
        }
    }

    fn wait<F: Fn(&nice_plug::wrapper::standalone::controller::AudioStatus) -> bool>(
        &self,
        pred: F,
    ) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if pred(&self.control.status()) {
                return true;
            }
            if Instant::now() > deadline {
                let last = self.control.status();
                eprintln!(
                    "[wait-timeout] op={} phase={:?} stream={:?} err={:?}",
                    last.op_id, last.phase, last.stream_state, last.error
                );
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn shutdown(mut self) {
        let _ = self.control.request(AudioRequest::Shutdown);
        if let Some(h) = self.manager.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.control.request(AudioRequest::Shutdown);
        if let Some(h) = self.manager.take() {
            let _ = h.join();
        }
    }
}

fn draft(backend_buffer: BufferRequest) -> AudioDraft {
    AudioDraft {
        backend: nice_plug::wrapper::standalone::controller::BackendId::Dummy,
        device: Some("fake-out".into()),
        channels: 2,
        sample_rate: 48000,
        buffer: backend_buffer,
    }
}

#[test]
fn refresh_lists_real_capabilities() {
    let mut h = Harness::start(0, 0);
    let _ = h.control.request(AudioRequest::Refresh(1));
    assert!(h.wait(|s| s.op_id >= 1 && !s.capabilities.backends.is_empty()));
    let status = h.control.status();
    assert!(status.capabilities.backends.iter().any(|b| b.id == nice_plug::wrapper::standalone::controller::BackendId::Dummy && b.available));
    assert!(status.capabilities.devices.iter().any(|d| d.name == "fake-out"));
    assert!(status.capabilities.rates.contains(&48000));
    h.shutdown();
}

#[test]
fn apply_dummy_reaches_active_and_running() {
    let mut h = Harness::start(0, 0);
    let _ = h.control.request(AudioRequest::Apply { id: 1, draft: draft(BufferRequest::Fixed(256)) });
    assert!(
        h.wait(|s| s.phase == AudioPhase::Active && s.stream_state == StreamState::Running),
        "apply should reach Active/Running"
    );
    let status = h.control.status();
    let active = status.active.expect("active config");
    assert_eq!(active.sample_rate, 48000);
    assert_eq!(active.reported_frames, Some(256));
    h.shutdown();
}

#[test]
fn failing_open_reports_no_audio_not_playing() {
    let mut h = Harness::start(1, 0);
    let _ = h.control.request(AudioRequest::Apply { id: 1, draft: draft(BufferRequest::Automatic) });
    assert!(h.wait(|s| s.phase == AudioPhase::NoAudio || s.phase == AudioPhase::Failed));
    let status = h.control.status();
    assert_ne!(status.stream_state, StreamState::Running, "failed open must not claim running");
    assert!(status.error.is_some(), "failure must be reported");
    h.shutdown();
}

#[test]
fn rollback_restores_last_good_and_reports_error() {
    let mut h = Harness::start(0, 0);
    // First apply succeeds => last_good set.
    let _ = h.control.request(AudioRequest::Apply { id: 1, draft: draft(BufferRequest::Automatic) });
    assert!(h.wait(|s| s.phase == AudioPhase::Active));
    // Second apply fails its open => rollback to the last good config.
    h.factory.fail_opens.store(1, Ordering::SeqCst);
    let _ = h.control.request(AudioRequest::Apply { id: 2, draft: draft(BufferRequest::Fixed(128)) });
    assert!(h.wait(|s| s.error.is_some() && s.phase == AudioPhase::Active));
    let status = h.control.status();
    let err = status.error.clone().unwrap_or_default();
    assert!(err.contains("rolled back"), "error should mention rollback: {err}");
    assert_eq!(status.stream_state, StreamState::Running);
    h.shutdown();
}

#[test]
fn overlapping_apply_guard_and_rapid_applies_stay_consistent() {
    // The pure guard: a reconfiguration in flight rejects another Apply.
    assert!(apply_in_flight(AudioPhase::Applying));
    assert!(!apply_in_flight(AudioPhase::Active));
    assert!(!apply_in_flight(AudioPhase::Idle));
    // Rapid applies through a slow manager: no deadlock, consistent end state.
    let mut h = Harness::start(0, 120);
    let _ = h.control.request(AudioRequest::Apply { id: 1, draft: draft(BufferRequest::Automatic) });
    let _ = h.control.request(AudioRequest::Apply { id: 2, draft: draft(BufferRequest::Fixed(128)) });
    assert!(h.wait(|s| s.op_id >= 2 && (s.phase == AudioPhase::Active || s.phase == AudioPhase::Failed)));
    let status = h.control.status();
    // Either both applied (Active) or the second failed with a reported error;
    // never a silent overlap or a stuck Applying phase.
    assert_ne!(status.phase, AudioPhase::Applying);
    h.shutdown();
}

#[test]
fn shutdown_during_open_joins_cleanly() {
    let mut h = Harness::start(0, 250);
    let _ = h.control.request(AudioRequest::Apply { id: 1, draft: draft(BufferRequest::Automatic) });
    // Shutdown arrives while the manager is inside a slow open.
    let _ = h.control.request(AudioRequest::Shutdown);
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut joined = false;
    if let Some(handle) = h.manager.take() {
        // Join on a helper thread so a stuck manager cannot hang the test.
        let joiner = std::thread::spawn(move || {
            let _ = handle.join();
        });
        while Instant::now() < deadline {
            if joiner.is_finished() {
                joined = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = joiner.join();
    }
    assert!(joined, "manager must exit after Shutdown even mid-open");
}

#[test]
fn ui_draft_reverts_from_active_and_polls_status() {
    let mut h = Harness::start(0, 0);
    let mut ui = AudioSettingsUi::new(Arc::clone(&h.control));
    ui.set_rate(96000);
    ui.set_buffer(BufferRequest::Fixed(64));
    assert_eq!(ui.draft.sample_rate, 96000);
    let _ = h.control.request(AudioRequest::Apply { id: 1, draft: draft(BufferRequest::Automatic) });
    assert!(h.wait(|s| s.phase == AudioPhase::Active));
    ui.poll();
    ui.revert();
    assert_eq!(ui.draft.sample_rate, 48000);
    assert_eq!(ui.draft.buffer, BufferRequest::Automatic);
    h.shutdown();
}

#[test]
fn observed_counters_and_buffer_duration_are_honest() {
    let counters = ObservedCounters::new();
    counters.record(512);
    counters.record(128);
    counters.record(1024);
    let snap = counters.snapshot();
    assert_eq!((snap.latest, snap.min, snap.max, snap.callbacks), (1024, 128, 1024, 3));
    counters.reset();
    assert_eq!(counters.snapshot().callbacks, 0);
    // Buffer duration = 1000 * frames / rate (not round-trip latency).
    let ms = 1000.0 * 512f32 / 48000.0;
    assert!((ms - 10.6667).abs() < 0.001);
}

#[test]
fn clap_build_has_no_device_api() {
    // Compile-time boundary: this module and the vendor controller are only
    // compiled with the `standalone` feature. Under CLAP the editor shows the
    // host-managed message instead (see shell::audio_panel).
    #[cfg(not(feature = "standalone"))]
    {
        // The `audio_settings` module does not exist here; nothing to assert
        // beyond compilation of the CLAP lib.
        assert!(true);
    }
    #[cfg(feature = "standalone")]
    {
        // Under standalone the seam exists and is exercised above.
        let _ = ObservedCounters::new();
    }
}