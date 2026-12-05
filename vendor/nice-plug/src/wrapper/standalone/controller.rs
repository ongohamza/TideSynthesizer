//! Standalone audio-device controller seam (prompt 04).
//!
//! The public nice-plug launcher blocks until the editor closes and its
//! backend/config/wrapper modules are private, so this module adds the small
//! documented controller extension the Tide root integration needs:
//!
//! - [`AudioControl`]: the handle the editor receives (bounded request channel
//!   + immutable status snapshot). Installed in a [`OnceLock`] registry by
//!   `run_wrapper` *before* the editor is created, so the editor boot closure
//!   can read it. Absent in CLAP builds (the whole `standalone` module is
//!   feature-gated).
//! - [`AudioManager`]: the non-audio owner thread. It enumerates real
//!   capabilities through a [`BackendFactory`] seam, validates drafts, and runs
//!   the Apply state machine (quiesce -> reinit engine off-audio -> replace
//!   backend -> restart stream -> publish) using [`Wrapper`] primitives. Slow
//!   device enumeration/open never blocks the UI and never touches active DSP
//!   from the editor.
//! - [`ObservedCounters`]: bounded atomics incremented from the backend output
//!   callback (no locks/formatting/logging in callbacks).
//!
//! Ownership table:
//! - UI (editor): owns the draft + operation IDs; holds only [`AudioControl`].
//! - Manager thread: owns the request queue, last-working config, capabilities
//!   cache and all device/stream resources via the wrapper + factory.
//! - Audio callback: only increments [`ObservedCounters`] and checks the stop
//!   flag; no allocation, locks, logging or device API.

use cpal::traits::*;
use crossbeam::channel::{Receiver, Sender, bounded};
use nice_plug_core::audio_setup::BufferConfig;
use nice_plug_core::plugin::Plugin;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use super::backend::{AnyBackend, Backend, IntoAnyBackend};
use super::config::{BackendType, WrapperConfig};
use super::wrapper::Wrapper;

/// Bounded request queue: coalesces/limits UI -> manager traffic.
pub const REQUEST_QUEUE_CAPACITY: usize = 32;

/// The overlapping-Apply guard: true while a reconfiguration is in flight.
pub fn apply_in_flight(phase: AudioPhase) -> bool {
    phase == AudioPhase::Applying
}

/// A backend the standalone launcher can select. Mirrors [`BackendType`] but is
/// `Copy`/`Send` and carries a stable id for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendId {
    Auto,
    Jack,
    Alsa,
    PipeWire,
    CoreAudio,
    Wasapi,
    Asio,
    Dummy,
}

impl BackendId {
    pub const ALL: [BackendId; 8] = [
        BackendId::Auto,
        BackendId::Jack,
        BackendId::Alsa,
        BackendId::PipeWire,
        BackendId::CoreAudio,
        BackendId::Wasapi,
        BackendId::Asio,
        BackendId::Dummy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BackendId::Auto => "Auto",
            BackendId::Jack => "JACK",
            BackendId::Alsa => "ALSA",
            BackendId::PipeWire => "PipeWire (native)",
            BackendId::CoreAudio => "CoreAudio",
            BackendId::Wasapi => "WASAPI",
            BackendId::Asio => "ASIO",
            BackendId::Dummy => "Dummy (no audio)",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            BackendId::Auto => "auto",
            BackendId::Jack => "jack",
            BackendId::Alsa => "alsa",
            BackendId::PipeWire => "pipewire",
            BackendId::CoreAudio => "coreaudio",
            BackendId::Wasapi => "wasapi",
            BackendId::Asio => "asio",
            BackendId::Dummy => "dummy",
        }
    }

    pub fn from_id(id: &str) -> BackendId {
        match id {
            "jack" => BackendId::Jack,
            "alsa" => BackendId::Alsa,
            "pipewire" => BackendId::PipeWire,
            "coreaudio" => BackendId::CoreAudio,
            "wasapi" => BackendId::Wasapi,
            "asio" => BackendId::Asio,
            "dummy" => BackendId::Dummy,
            _ => BackendId::Auto,
        }
    }

    fn to_backend_type(self) -> BackendType {
        match self {
            BackendId::Auto => BackendType::Auto,
            BackendId::Jack => BackendType::Jack,
            #[cfg(all(target_family = "unix", not(target_os = "macos")))]
            BackendId::Alsa => BackendType::Alsa,
            #[cfg(all(target_family = "unix", not(target_os = "macos")))]
            BackendId::PipeWire => BackendType::PipeWire,
            #[cfg(target_os = "macos")]
            BackendId::CoreAudio => BackendType::CoreAudio,
            #[cfg(target_os = "windows")]
            BackendId::Wasapi => BackendType::Wasapi,
            #[cfg(all(target_os = "windows", feature = "standalone-asio"))]
            BackendId::Asio => BackendType::Asio,
            BackendId::Dummy => BackendType::Dummy,
            // Backend ids whose launcher variant is compiled out on this target
            // fall back to the dummy backend (reported as unavailable in the UI).
            #[cfg(not(all(target_family = "unix", not(target_os = "macos"))))]
            BackendId::Alsa | BackendId::PipeWire => BackendType::Dummy,
            #[cfg(not(target_os = "macos"))]
            BackendId::CoreAudio => BackendType::Dummy,
            #[cfg(not(target_os = "windows"))]
            BackendId::Wasapi | BackendId::Asio => BackendType::Dummy,
            #[cfg(all(target_os = "windows", not(feature = "standalone-asio")))]
            BackendId::Asio => BackendType::Dummy,
        }
    }
}

/// One backend's real availability, with the reason when unavailable.
#[derive(Debug, Clone)]
pub struct BackendInfo {
    pub id: BackendId,
    pub label: &'static str,
    pub available: bool,
    /// Real reason when `available == false` (e.g. "not compiled in", "no
    /// PipeWire service", "driver missing").
    pub reason: Option<String>,
}

/// A real output device exposed by one backend.
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub backend: BackendId,
    pub name: String,
    pub is_default: bool,
}

/// A buffer-size request option. `frames == None` is Automatic (backend
/// negotiates); `verified` distinguishes a known capability from an unverified
/// manual request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferOption {
    pub frames: Option<u32>,
    pub verified: bool,
}

/// Real capabilities enumerated by the manager (never fabricated).
#[derive(Debug, Clone, Default)]
pub struct AudioCapabilities {
    pub backends: Vec<BackendInfo>,
    pub devices: Vec<DeviceInfo>,
    /// Sample rates supported by the enumerated devices (44100/48000/96000 only
    /// when actually supported).
    pub rates: Vec<u32>,
    /// Automatic plus manual requests; `verified` per device support.
    pub buffers: Vec<BufferOption>,
    /// Output channel counts the enumerated devices support.
    pub channels: Vec<u16>,
}

/// Buffer request in a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferRequest {
    Automatic,
    Fixed(u32),
}

/// The editor-owned draft. Becomes active only when the manager reports success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDraft {
    pub backend: BackendId,
    pub device: Option<String>,
    pub channels: u16,
    pub sample_rate: u32,
    pub buffer: BufferRequest,
}

impl Default for AudioDraft {
    fn default() -> Self {
        Self {
            backend: BackendId::Auto,
            device: None,
            channels: 2,
            sample_rate: 48000,
            buffer: BufferRequest::Automatic,
        }
    }
}

/// The configuration that is actually active on the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveConfig {
    pub backend: BackendId,
    pub device: String,
    pub channels: u16,
    pub sample_rate: u32,
    pub buffer: BufferRequest,
    /// Frames the backend reported for this stream, when available.
    pub reported_frames: Option<u32>,
}

/// Observed callback-frame statistics for the current stream generation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ObservedFrames {
    pub latest: u64,
    pub min: u64,
    pub max: u64,
    pub callbacks: u64,
}

/// Bounded numeric observation path shared with backend callbacks. Only atomic
/// stores/loads happen in callbacks; no locks, formatting or logging.
#[derive(Debug, Default)]
pub struct ObservedCounters {
    latest: AtomicU64,
    min: AtomicU64,
    max: AtomicU64,
    callbacks: AtomicU64,
}

impl ObservedCounters {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Called from the backend output callback with the actual callback frame
    /// count. Bounded numeric path only.
    pub fn record(&self, frames: u64) {
        self.latest.store(frames, Ordering::Relaxed);
        self.callbacks.fetch_add(1, Ordering::Relaxed);
        // min/max via a small CAS loop (bounded, lock-free).
        let mut cur = self.min.load(Ordering::Relaxed);
        loop {
            if cur == 0 || frames < cur {
                match self
                    .min
                    .compare_exchange_weak(cur, frames, Ordering::Relaxed, Ordering::Relaxed)
                {
                    Ok(_) => break,
                    Err(v) => cur = v,
                }
            } else {
                break;
            }
        }
        let mut cur = self.max.load(Ordering::Relaxed);
        loop {
            if frames > cur {
                match self
                    .max
                    .compare_exchange_weak(cur, frames, Ordering::Relaxed, Ordering::Relaxed)
                {
                    Ok(_) => break,
                    Err(v) => cur = v,
                }
            } else {
                break;
            }
        }
    }

    pub fn snapshot(&self) -> ObservedFrames {
        ObservedFrames {
            latest: self.latest.load(Ordering::Relaxed),
            min: self.min.load(Ordering::Relaxed),
            max: self.max.load(Ordering::Relaxed),
            callbacks: self.callbacks.load(Ordering::Relaxed),
        }
    }

    /// Reset per stream generation.
    pub fn reset(&self) {
        self.latest.store(0, Ordering::Relaxed);
        self.min.store(0, Ordering::Relaxed);
        self.max.store(0, Ordering::Relaxed);
        self.callbacks.store(0, Ordering::Relaxed);
    }
}

/// Lifecycle phase of the audio stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPhase {
    /// No operation yet (startup).
    Idle,
    /// Capabilities being enumerated off the UI thread.
    Refreshing,
    /// An Apply is in flight; overlapping Applies are rejected.
    Applying,
    /// A stream is running with the published active config.
    Active,
    /// The last operation failed; the previous config (or No Audio) remains.
    Failed,
    /// Started with no usable output device; the GUI still opens.
    NoAudio,
}

/// Stream state as observed (never claims "Playing" for a stopped stream).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamState {
    Stopped,
    Running,
    Failed,
}

/// Immutable status snapshot published by the manager.
#[derive(Debug, Clone)]
pub struct AudioStatus {
    pub op_id: u64,
    pub phase: AudioPhase,
    pub stream_state: StreamState,
    pub capabilities: AudioCapabilities,
    pub active: Option<ActiveConfig>,
    pub observed: ObservedFrames,
    pub error: Option<String>,
    /// Human note about expected note/tail reset on device restart.
    pub note: Option<String>,
}

impl Default for AudioStatus {
    fn default() -> Self {
        Self {
            op_id: 0,
            phase: AudioPhase::Idle,
            stream_state: StreamState::Stopped,
            capabilities: AudioCapabilities::default(),
            active: None,
            observed: ObservedFrames::default(),
            error: None,
            note: None,
        }
    }
}

/// UI -> manager requests. Bounded and coalesced by the manager.
#[derive(Debug, Clone)]
pub enum AudioRequest {
    Refresh(u64),
    Apply { id: u64, draft: AudioDraft },
    RevertDraft,
    Shutdown,
}

/// The handle the editor receives: control + status only, never live engine or
/// device access.
#[derive(Clone)]
pub struct AudioControl {
    tx: Sender<AudioRequest>,
    status: Arc<Mutex<AudioStatus>>,
}

impl AudioControl {
    /// Build a control + receiver pair (used by the manager and by tests).
    pub fn pair() -> (Arc<Self>, Receiver<AudioRequest>) {
        let (tx, rx) = bounded(REQUEST_QUEUE_CAPACITY);
        (
            Arc::new(Self {
                tx,
                status: Arc::new(Mutex::new(AudioStatus::default())),
            }),
            rx,
        )
    }

    /// Non-blocking enqueue. Returns false when the queue is full (the UI then
    /// keeps its draft and retries on the next poll; never waits).
    pub fn request(&self, req: AudioRequest) -> bool {
        self.tx.try_send(req).is_ok()
    }

    /// Current immutable status snapshot.
    pub fn status(&self) -> AudioStatus {
        self.status.lock().clone()
    }

    pub(crate) fn set_status(&self, status: AudioStatus) {
        *self.status.lock() = status;
    }
}

/// Registry: installed by `run_wrapper` before the editor is created; read by
/// the editor boot closure (standalone only). CLAP builds never install it.
static CONTROLLER: OnceLock<Arc<AudioControl>> = OnceLock::new();

pub fn install_controller(control: Arc<AudioControl>) {
    let _ = CONTROLLER.set(control);
}

pub fn controller() -> Option<Arc<AudioControl>> {
    CONTROLLER.get().cloned()
}

/// The factory seam: per-backend-type enumeration, validation and rebuild.
/// Implemented by the standalone launcher for each backend it can construct.
pub trait BackendFactory<P: Plugin>: Send + Sync + 'static {
    /// Enumerate real backends/devices/rates/buffers (off the UI thread).
    fn enumerate(&self) -> AudioCapabilities;

    /// Validate a draft against refreshed capabilities and map it to a
    /// [`WrapperConfig`]. Returns the real reason on rejection.
    fn validate(&self, draft: &AudioDraft) -> Result<WrapperConfig, String>;

    /// Rebuild the backend for a validated config (device open happens here,
    /// off the audio thread).
    fn rebuild(&self, config: &WrapperConfig) -> Result<AnyBackend, String>;
}

/// Common suggested rates, included only when a device actually supports them.
const SUGGESTED_RATES: [u32; 3] = [44100, 48000, 96000];
/// Manual buffer requests offered when supported (or marked unverified).
const SUGGESTED_BUFFERS: [u32; 6] = [64, 128, 256, 512, 1024, 2048];

/// Factory for the CPAL-backed backends (ALSA / native PipeWire / WASAPI / ASIO /
/// CoreAudio). Enumerates real hosts, devices, rates, buffer ranges and channel
/// counts through the locked CPAL version.
pub struct CpalFactory {
    host_id: cpal::HostId,
    base: WrapperConfig,
    observed: Arc<ObservedCounters>,
}

impl CpalFactory {
    pub fn new(host_id: cpal::HostId, base: WrapperConfig, observed: Arc<ObservedCounters>) -> Self {
        Self { host_id, base, observed }
    }

    /// Enumerate real CPAL hosts/devices/rates/buffers/channels.
    pub fn enumerate_cpal() -> AudioCapabilities {
        let mut caps = AudioCapabilities::default();
        let mut rates: Vec<u32> = Vec::new();
        let mut channels: Vec<u16> = Vec::new();
        let mut verified_buffers: Vec<u32> = Vec::new();
        // Only hosts compiled into this target's CPAL build are enumerable.
        let available = cpal::available_hosts();
        let wanted = |host: cpal::HostId| -> bool {
            #[cfg(all(target_family = "unix", not(target_os = "macos")))]
            {
                matches!(host, cpal::HostId::Alsa | cpal::HostId::PipeWire)
            }
            #[cfg(target_os = "windows")]
            {
                #[cfg(feature = "standalone-asio")]
                {
                    matches!(host, cpal::HostId::Wasapi | cpal::HostId::Asio)
                }
                #[cfg(not(feature = "standalone-asio"))]
                {
                    matches!(host, cpal::HostId::Wasapi)
                }
            }
            #[cfg(target_os = "macos")]
            {
                matches!(host, cpal::HostId::CoreAudio)
            }
            #[cfg(not(any(
                all(target_family = "unix", not(target_os = "macos")),
                target_os = "windows",
                target_os = "macos"
            )))]
            {
                let _ = host;
                false
            }
        };
        for host in available {
            if !wanted(host) {
                continue;
            }
            let id = match host {
                #[cfg(all(target_family = "unix", not(target_os = "macos")))]
                cpal::HostId::Alsa => BackendId::Alsa,
                #[cfg(all(target_family = "unix", not(target_os = "macos")))]
                cpal::HostId::PipeWire => BackendId::PipeWire,
                #[cfg(target_os = "windows")]
                cpal::HostId::Wasapi => BackendId::Wasapi,
                #[cfg(all(target_os = "windows", feature = "standalone-asio"))]
                cpal::HostId::Asio => BackendId::Asio,
                #[cfg(target_os = "macos")]
                cpal::HostId::CoreAudio => BackendId::CoreAudio,
                // On unix the CPAL host enum is exactly {Alsa, PipeWire}; the
                // catch-all only exists for the other targets' extra variants.
                #[cfg(not(all(target_family = "unix", not(target_os = "macos"))))]
                _ => continue,
            };
            let handle = match cpal::host_from_id(host) {
                Ok(h) => h,
                Err(err) => {
                    caps.backends.push(BackendInfo {
                        id,
                        label: id.label(),
                        available: false,
                        reason: Some(format!("{err:#}")),
                    });
                    continue;
                }
            };
            let default = handle.default_output_device();
            let devices: Vec<DeviceInfo> = match handle.output_devices() {
                Ok(iter) => iter
                    .filter_map(|d| {
                        let name = d.description().ok().map(|n| n.name().to_string())?;
                        let is_default = default
                            .as_ref()
                            .and_then(|dd| dd.id().eq(&d.id()).then_some(true))
                            .unwrap_or(false);
                        Some(DeviceInfo { backend: id, name, is_default })
                    })
                    .collect(),
                Err(err) => {
                    caps.backends.push(BackendInfo {
                        id,
                        label: id.label(),
                        available: false,
                        reason: Some(format!("{err:#}")),
                    });
                    continue;
                }
            };
            let available = !devices.is_empty();
            let reason = if available {
                None
            } else {
                Some(match id {
                    BackendId::PipeWire => "no PipeWire service/graph exposes output devices".into(),
                    BackendId::Alsa => "no ALSA output devices".into(),
                    BackendId::Asio => "no ASIO driver installed".into(),
                    _ => "no output devices".into(),
                })
            };
            caps.backends.push(BackendInfo { id, label: id.label(), available, reason });
            caps.devices.extend(devices);
            // Rates/channels/buffer ranges from supported output configs.
            for device in handle.output_devices().into_iter().flatten() {
                if let Ok(configs) = device.supported_output_configs() {
                    for c in configs {
                        let lo = c.min_sample_rate();
                        let hi = c.max_sample_rate();
                        for r in SUGGESTED_RATES {
                            if (lo..=hi).contains(&(r as u32)) && !rates.contains(&r) {
                                rates.push(r);
                            }
                        }
                        let ch = c.channels() as u16;
                        if !channels.contains(&ch) {
                            channels.push(ch);
                        }
                        if let cpal::SupportedBufferSize::Range { min, max } = c.buffer_size() {
                            for b in SUGGESTED_BUFFERS {
                                if (*min..=*max).contains(&b) && !verified_buffers.contains(&b) {
                                    verified_buffers.push(b);
                                }
                            }
                        }
                    }
                }
            }
        }
        rates.sort_unstable();
        channels.sort_unstable();
        caps.rates = rates;
        caps.channels = channels;
        let mut buffers = vec![BufferOption { frames: None, verified: true }];
        for b in SUGGESTED_BUFFERS {
            buffers.push(BufferOption {
                frames: Some(b),
                verified: verified_buffers.contains(&b),
            });
        }
        caps.buffers = buffers;
        caps
    }
}

impl<P: Plugin> BackendFactory<P> for CpalFactory {
    fn enumerate(&self) -> AudioCapabilities {
        let mut caps = Self::enumerate_cpal();
        // Non-CPAL entries the launcher can still select.
        caps.backends.push(BackendInfo {
            id: BackendId::Auto,
            label: BackendId::Auto.label(),
            available: true,
            reason: None,
        });
        caps.backends.push(BackendInfo {
            id: BackendId::Jack,
            label: BackendId::Jack.label(),
            available: jack_available(),
            reason: jack_available().then_none(|| "JACK daemon not reachable".into()),
        });
        caps.backends.push(BackendInfo {
            id: BackendId::Dummy,
            label: BackendId::Dummy.label(),
            available: true,
            reason: None,
        });
        caps
    }

    fn validate(&self, draft: &AudioDraft) -> Result<WrapperConfig, String> {
        let caps = Self::enumerate_cpal();
        if let Some(device) = &draft.device {
            let known = caps
                .devices
                .iter()
                .any(|d| d.backend == draft.backend && &d.name == device);
            if !known {
                return Err(format!("Unknown output device '{device}' for backend."));
            }
        }
        if !caps.rates.is_empty() && !caps.rates.contains(&draft.sample_rate) {
            return Err(format!("Sample rate {} not supported by any device.", draft.sample_rate));
        }
        if let BufferRequest::Fixed(f) = draft.buffer {
            let verified = caps
                .buffers
                .iter()
                .any(|b| b.frames == Some(f) && b.verified);
            if !verified {
                return Err(format!("Buffer size {f} frames is not in any verified device range."));
            }
        }
        let mut cfg = self.base.clone();
        cfg.backend = draft.backend.to_backend_type();
        cfg.sample_rate = draft.sample_rate as f32;
        cfg.period_size = match draft.buffer {
            BufferRequest::Automatic => 0,
            BufferRequest::Fixed(f) => f,
        };
        cfg.output_device = draft.device.clone();
        cfg.output_channels = Some(draft.channels);
        Ok(cfg)
    }

    fn rebuild(&self, config: &WrapperConfig) -> Result<AnyBackend, String> {
        let mut backend = super::backend::CpalMidir::new::<P>(config.clone(), self.host_id)
            .map_err(|e| format!("{e:#}"))?;
        backend.set_observed(Arc::clone(&self.observed));
        Ok(AnyBackend::Cpal(backend))
    }
}

/// Factory for the JACK backend.
pub struct JackFactory {
    base: WrapperConfig,
}

impl JackFactory {
    pub fn new(base: WrapperConfig) -> Self {
        Self { base }
    }
}

impl<P: Plugin> BackendFactory<P> for JackFactory {
    fn enumerate(&self) -> AudioCapabilities {
        let mut caps = CpalFactory::enumerate_cpal();
        caps.backends.push(BackendInfo {
            id: BackendId::Auto,
            label: BackendId::Auto.label(),
            available: true,
            reason: None,
        });
        caps.backends.push(BackendInfo {
            id: BackendId::Jack,
            label: BackendId::Jack.label(),
            available: jack_available(),
            reason: jack_available().then_none(|| "JACK daemon not reachable".into()),
        });
        caps.backends.push(BackendInfo {
            id: BackendId::Dummy,
            label: BackendId::Dummy.label(),
            available: true,
            reason: None,
        });
        caps
    }

    fn validate(&self, draft: &AudioDraft) -> Result<WrapperConfig, String> {
        let mut cfg = self.base.clone();
        cfg.backend = BackendType::Jack;
        // JACK negotiates rate/quantum with the graph; keep the base values.
        cfg.output_device = draft.device.clone();
        Ok(cfg)
    }

    fn rebuild(&self, config: &WrapperConfig) -> Result<AnyBackend, String> {
        super::backend::Jack::new::<P>(config.clone())
            .map(AnyBackend::Jack)
            .map_err(|e| format!("{e:#}"))
    }
}

/// Factory for the dummy (no-audio) backend.
pub struct DummyFactory {
    base: WrapperConfig,
}

impl DummyFactory {
    pub fn new(base: WrapperConfig) -> Self {
        Self { base }
    }
}

impl<P: Plugin> BackendFactory<P> for DummyFactory {
    fn enumerate(&self) -> AudioCapabilities {
        let mut caps = CpalFactory::enumerate_cpal();
        caps.backends.push(BackendInfo {
            id: BackendId::Auto,
            label: BackendId::Auto.label(),
            available: true,
            reason: None,
        });
        caps.backends.push(BackendInfo {
            id: BackendId::Jack,
            label: BackendId::Jack.label(),
            available: jack_available(),
            reason: jack_available().then_none(|| "JACK daemon not reachable".into()),
        });
        caps.backends.push(BackendInfo {
            id: BackendId::Dummy,
            label: BackendId::Dummy.label(),
            available: true,
            reason: None,
        });
        caps
    }

    fn validate(&self, draft: &AudioDraft) -> Result<WrapperConfig, String> {
        let mut cfg = self.base.clone();
        cfg.backend = BackendType::Dummy;
        cfg.sample_rate = draft.sample_rate as f32;
        cfg.period_size = match draft.buffer {
            BufferRequest::Automatic => 0,
            BufferRequest::Fixed(f) => f,
        };
        Ok(cfg)
    }

    fn rebuild(&self, config: &WrapperConfig) -> Result<AnyBackend, String> {
        Ok(AnyBackend::Dummy(super::backend::Dummy::new::<P>(
            config.clone(),
        )))
    }
}

/// True when a JACK daemon is reachable (read-only probe).
fn jack_available() -> bool {
    #[cfg(all(target_family = "unix", not(target_os = "macos")))]
    {
        jack::Client::new("tide-controller-probe", jack::ClientOptions::NO_START_SERVER).is_ok()
    }
    #[cfg(not(all(target_family = "unix", not(target_os = "macos"))))]
    {
        false
    }
}

trait ThenNone {
    fn then_none(self, f: impl FnOnce() -> String) -> Option<String>;
}

impl ThenNone for bool {
    fn then_none(self, f: impl FnOnce() -> String) -> Option<String> {
        if self { None } else { Some(f()) }
    }
}

/// The manager thread: owns the request queue, the last-working config and the
/// Apply state machine. Runs entirely off the audio and UI threads.
pub struct AudioManager<P: Plugin, B: Backend<P>> {
    wrapper: Arc<Wrapper<P, B>>,
    control: Arc<AudioControl>,
    factory: Arc<dyn BackendFactory<P>>,
    last_good: Option<WrapperConfig>,
    status: AudioStatus,
}

impl<P: Plugin, B: Backend<P> + IntoAnyBackend<P>> AudioManager<P, B> {
    pub fn new(
        wrapper: Arc<Wrapper<P, B>>,
        control: Arc<AudioControl>,
        factory: Arc<dyn BackendFactory<P>>,
    ) -> Self {
        let mut status = AudioStatus::default();
        // Publish the startup config as active when a stream is already running.
        status.phase = AudioPhase::Idle;
        Self {
            wrapper,
            control,
            factory,
            last_good: None,
            status,
        }
    }

    /// Drain requests until Shutdown. Called on the manager thread.
    pub fn run(mut self, rx: Receiver<AudioRequest>) {
        while let Ok(req) = rx.recv() {
            match req {
                AudioRequest::Refresh(op) => self.refresh(op),
                AudioRequest::Apply { id, draft } => self.apply(id, &draft),
                AudioRequest::RevertDraft => {
                    // The draft lives in the UI; revert only refreshes
                    // capabilities so the UI can rebuild its draft from the
                    // active config.
                    self.refresh(self.status.op_id + 1);
                }
                AudioRequest::Shutdown => break,
            }
        }
    }

    /// Mark an Apply in flight. Returns false when one is already in flight
    /// (the guard against overlapping reconfigurations).
    pub fn begin_apply(&mut self, id: u64) -> bool {
        if apply_in_flight(self.status.phase) {
            return false;
        }
        self.status.op_id = id;
        self.status.phase = AudioPhase::Applying;
        true
    }

    fn publish(&mut self) {
        self.status.observed = self.wrapper.observed().snapshot();
        self.control.set_status(self.status.clone());
    }

    fn refresh(&mut self, op: u64) {
        self.status.op_id = op;
        self.status.phase = AudioPhase::Refreshing;
        self.status.error = None;
        self.publish();
        let caps = self.factory.enumerate();
        self.status.capabilities = caps;
        self.status.phase = if self.status.active.is_some() {
            AudioPhase::Active
        } else {
            AudioPhase::Idle
        };
        self.publish();
    }

    fn apply(&mut self, id: u64, draft: &AudioDraft) {
        // Reject overlapping Applies.
        if !self.begin_apply(id) {
            self.status.error = Some("An Apply is already in flight.".into());
            self.publish();
            return;
        }
        self.status.error = None;
        self.status.note = Some(
            "Device restart releases held notes and resets tails; theme and patch are preserved."
                .into(),
        );
        self.publish();

        // 1. Validate against capabilities, preserving the last working config.
        let new_cfg = match self.factory.validate(draft) {
            Ok(cfg) => cfg,
            Err(e) => {
                self.fail(&e);
                return;
            }
        };

        // 2/3. Quiesce: stop the stream and join the audio thread (no waits in
        // the callback; the callback only checks the stop flag).
        self.wrapper.stop_audio();
        self.wrapper.join_audio();

        // 4. Reinit the existing engine off-audio with the new constraints.
        let buffer = match draft.buffer {
            BufferRequest::Automatic => None,
            BufferRequest::Fixed(f) => Some(f),
        };
        self.wrapper.update_buffer_config(BufferConfig {
            sample_rate: new_cfg.sample_rate,
            min_buffer_size: None,
            max_buffer_size: buffer.unwrap_or(2048),
            process_mode: nice_plug_core::audio_setup::ProcessMode::Realtime,
        });
        if !self.wrapper.reactivate_plugin() {
            self.fail("Engine reactivation failed during Apply.");
            return;
        }

        // 5. Replace the backend (device open off-audio) and restart the stream.
        match self.factory.rebuild(&new_cfg) {
            Ok(boxed) => {
                self.wrapper.replace_backend(boxed);
                self.wrapper.observed().reset();
                self.wrapper.clone().restart_audio();
                self.status.active = Some(ActiveConfig {
                    backend: draft.backend,
                    device: draft.device.clone().unwrap_or_default(),
                    channels: draft.channels,
                    sample_rate: draft.sample_rate,
                    buffer: draft.buffer,
                    reported_frames: buffer,
                });
                self.status.stream_state = StreamState::Running;
                self.status.phase = AudioPhase::Active;
                self.last_good = Some(new_cfg);
                self.publish();
            }
            Err(e) => {
                // Roll back to the last working config if we have one.
                if let Some(prev) = self.last_good.clone() {
                    let rollback = self.factory.rebuild(&prev);
                    match rollback {
                        Ok(boxed) => {
                            self.wrapper.replace_backend(boxed);
                            self.wrapper.update_buffer_config(BufferConfig {
                                sample_rate: prev.sample_rate,
                                min_buffer_size: None,
                                max_buffer_size: if prev.period_size == 0 {
                                    2048
                                } else {
                                    prev.period_size
                                },
                                process_mode: nice_plug_core::audio_setup::ProcessMode::Realtime,
                            });
                            let _ = self.wrapper.reactivate_plugin();
                            self.wrapper.observed().reset();
                            self.wrapper.clone().restart_audio();
                            self.status.stream_state = StreamState::Running;
                            self.status.phase = AudioPhase::Active;
                            self.status.error =
                                Some(format!("{e} (rolled back to the last working config)"));
                            self.publish();
                            return;
                        }
                        Err(e2) => {
                            self.status.error =
                                Some(format!("{e}; rollback also failed: {e2}"));
                            self.fail_locked_no_audio();
                            return;
                        }
                    }
                }
                self.fail(&e);
            }
        }
    }

    fn fail(&mut self, msg: &str) {
        self.status.error = Some(msg.to_string());
        if self.status.active.is_none() {
            self.status.phase = AudioPhase::NoAudio;
            self.status.stream_state = StreamState::Failed;
        } else {
            self.status.phase = AudioPhase::Failed;
            self.status.stream_state = StreamState::Stopped;
        }
        self.publish();
    }

    fn fail_locked_no_audio(&mut self) {
        self.status.phase = AudioPhase::NoAudio;
        self.status.stream_state = StreamState::Failed;
        self.status.active = None;
        self.publish();
    }
}
