//! Bounded lock-free numeric telemetry (Prompt 03).
//!
//! The audio callback publishes fixed-size numeric state (held-key bitmaps,
//! voice count, true L/R peak/RMS, clip and queue counters) with a seqlock
//! (atomic stores + a release sequence bump). The UI reads with a bounded
//! acquire retry. NO mutex, NO allocation, NO blocking on either side; a frozen
//! or closed UI can never stall the audio callback, and the callback never
//! waits on the UI. Capture demand controls observation only, never the DSP.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

/// 128 key bits per origin (UI pointer vs host MIDI), channel-summarised.
pub type HeldBits = [u64; 2];

#[derive(Debug, Default)]
pub struct Telemetry {
    seq: AtomicU64,
    ui_held: [AtomicU64; 2],
    host_held: [AtomicU64; 2],
    voices: AtomicU32,
    /// f32 bit patterns (load/store as u32, no float atomics needed).
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
    pub rms_l: AtomicU32,
    pub rms_r: AtomicU32,
    pub clip: AtomicU64,
    pub ui_lane_drops: AtomicU64,
    pub callbacks: AtomicU64,
    /// Smoothed callback CPU load fraction (elapsed/budget), f32 bits.
    pub cpu_load: AtomicU32,
}

impl Telemetry {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Audio-side publish: relaxed payload stores then a release sequence bump.
    pub fn publish(&self, ui: &HeldBits, host: &HeldBits, voices: u32, pl: f32, pr: f32, rl: f32, rr: f32) {
        self.ui_held[0].store(ui[0], Ordering::Relaxed);
        self.ui_held[1].store(ui[1], Ordering::Relaxed);
        self.host_held[0].store(host[0], Ordering::Relaxed);
        self.host_held[1].store(host[1], Ordering::Relaxed);
        self.voices.store(voices, Ordering::Relaxed);
        self.peak_l.store(pl.to_bits(), Ordering::Relaxed);
        self.peak_r.store(pr.to_bits(), Ordering::Relaxed);
        self.rms_l.store(rl.to_bits(), Ordering::Relaxed);
        self.rms_r.store(rr.to_bits(), Ordering::Relaxed);
        self.seq.fetch_add(1, Ordering::Release);
    }

    /// UI-side read of footer metrics (voices, L/R peak/RMS, clip, cpu). Relaxed
    /// loads of independently-published atomics; bounded, no locks, no heap.
    pub fn read_metrics(&self) -> (u32, f32, f32, f32, f32, u64, f32) {
        (
            self.voices.load(Ordering::Relaxed),
            f32::from_bits(self.peak_l.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_r.load(Ordering::Relaxed)),
            f32::from_bits(self.rms_l.load(Ordering::Relaxed)),
            f32::from_bits(self.rms_r.load(Ordering::Relaxed)),
            self.clip.load(Ordering::Relaxed),
            f32::from_bits(self.cpu_load.load(Ordering::Relaxed)),
        )
    }

    /// Audio-side publish of smoothed callback CPU load (elapsed/budget).
    pub fn publish_cpu(&self, load: f32) {
        self.cpu_load.store(load.to_bits(), Ordering::Relaxed);
    }

    /// UI-side bounded seqlock read of the held bitmaps + voice count.
    pub fn read_held(&self) -> (HeldBits, HeldBits, u32) {
        for _ in 0..4 {
            let s = self.seq.load(Ordering::Acquire);
            let ui = [
                self.ui_held[0].load(Ordering::Relaxed),
                self.ui_held[1].load(Ordering::Relaxed),
            ];
            let host = [
                self.host_held[0].load(Ordering::Relaxed),
                self.host_held[1].load(Ordering::Relaxed),
            ];
            let v = self.voices.load(Ordering::Relaxed);
            if self.seq.load(Ordering::Acquire) == s {
                return (ui, host, v);
            }
        }
        ([0, 0], [0, 0], 0)
    }

    pub fn ui_held_key(&self, key: u8) -> bool {
        let (ui, _, _) = self.read_held();
        held_bit(&ui, key)
    }

    pub fn host_held_key(&self, key: u8) -> bool {
        let (_, host, _) = self.read_held();
        held_bit(&host, key)
    }

    pub fn voices(&self) -> u32 {
        self.voices.load(Ordering::Relaxed)
    }
    pub fn peak_l(&self) -> f32 {
        f32::from_bits(self.peak_l.load(Ordering::Relaxed))
    }
    pub fn peak_r(&self) -> f32 {
        f32::from_bits(self.peak_r.load(Ordering::Relaxed))
    }
}

pub fn held_bit(bits: &HeldBits, key: u8) -> bool {
    let k = key as usize;
    if k >= 128 {
        return false;
    }
    (bits[k / 64] >> (k % 64)) & 1 == 1
}

pub fn set_bit(bits: &mut HeldBits, key: u8, on: bool) {
    let k = key as usize;
    if k >= 128 {
        return;
    }
    if on {
        bits[k / 64] |= 1u64 << (k % 64);
    } else {
        bits[k / 64] &= !(1u64 << (k % 64));
    }
}
/// Single shared sample-rate + monotonic stream generation handle (Prompt 03).
/// The SAME Arc is passed to the engine owner, the analysis worker and the
/// editor, so rate and generation never diverge. Generation bumps on every
/// reset / reactivation / visibility discontinuity (not on rate value alone).
#[derive(Debug, Default)]
pub struct Clock {
    pub rate: AtomicU32,
    pub generation: AtomicU64,
    /// Active tempo (host transport when valid, else fallback), f32 bits.
    pub tempo: AtomicU32,
}

impl Clock {
    pub fn new(rate: u32) -> Arc<Self> {
        Arc::new(Self {
            rate: AtomicU32::new(rate),
            generation: AtomicU64::new(1),
            tempo: AtomicU32::new(120f32.to_bits()),
        })
    }
    pub fn bump(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }
    pub fn rate(&self) -> u32 {
        self.rate.load(Ordering::Acquire)
    }
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    pub fn set_tempo(&self, bpm: f32) {
        self.tempo.store(bpm.to_bits(), Ordering::Relaxed);
    }
    pub fn tempo(&self) -> f32 {
        f32::from_bits(self.tempo.load(Ordering::Relaxed))
    }
}

impl Telemetry {
    /// Off-audio observation reset: when the stream stops / a device apply tears
    /// down processing, no callback will drain pending releases, so the observed
    /// held state must not freeze lit. This clears OBSERVATION only, never DSP.
    pub fn clear_held(&self) {
        self.publish(&[0, 0], &[0, 0], 0, 0.0, 0.0, 0.0, 0.0);
    }
}

/// GUI -> engine performance input (transient wheels). Lock-free atomics written
/// by the editor, read once per callback by the adapter. Never serialized.
#[derive(Debug, Default)]
pub struct PerfInput {
    /// UI pitch wheel normalized [-1,1] (f32 bits), springs to 0 on release.
    pub ui_bend: AtomicU32,
    /// UI mod wheel latched [0,1] (f32 bits).
    pub mod_wheel: AtomicU32,
    /// Selected bank: 0=seed (tide-original), 1=tuned recovered.
    pub bank: AtomicU32,
    /// 16-step ARP pattern packed on|note<<1|vel<<8 (GUI writes, audio reads).
    pub arp_pattern: [AtomicU32; 16],
}

impl PerfInput {
    pub fn new() -> Arc<Self> { Arc::new(Self::default()) }
    pub fn set_ui_bend(&self, v: f32) { self.ui_bend.store(v.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed); }
    pub fn set_mod_wheel(&self, v: f32) { self.mod_wheel.store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed); }
    pub fn ui_bend(&self) -> f32 { f32::from_bits(self.ui_bend.load(Ordering::Relaxed)) }
    pub fn mod_wheel(&self) -> f32 { f32::from_bits(self.mod_wheel.load(Ordering::Relaxed)) }
    pub fn set_bank(&self, b: u32) { self.bank.store(b.min(1), Ordering::Relaxed); }
    pub fn bank(&self) -> u32 { self.bank.load(Ordering::Relaxed).min(1) }
    pub fn set_arp_step(&self, i: usize, packed: u32) {
        if i < 16 { self.arp_pattern[i].store(packed, Ordering::Relaxed); }
    }
    pub fn arp_step(&self, i: usize) -> u32 {
        if i < 16 { self.arp_pattern[i].load(Ordering::Relaxed) } else { 0 }
    }
    pub fn arp_pattern(&self) -> [u32; 16] {
        let mut p = [0u32; 16];
        for i in 0..16 { p[i] = self.arp_pattern[i].load(Ordering::Relaxed); }
        p
    }
}
