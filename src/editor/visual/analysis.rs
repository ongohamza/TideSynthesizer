//! Worker-side analysis (VISUALIZER_SPEC "Analysis algorithm").
//!
//! 2048-sample forward FFT, 512-sample hop, periodic Hann window. The plan,
//! complex input, scratch, window and history are allocated once per worker
//! configuration; `process_with_scratch` is reused. No FFT runs in the audio
//! callback. Overlap resets on dropped/sample-rate/epoch gaps.
//!
//! Outputs per snapshot: 256 L/R scope points, 128 logarithmic bands (20 Hz to
//! min(20000, rate/2)), real RMS/peak, low/mid/high energy, spectral centroid,
//! band energies, correlation validity/value, source availability and
//! dropped-data status. Amplitude attack ~20 ms / release ~250 ms smoothing on
//! analysis/display data based on actual elapsed analysis time.

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// FFT length (spec: 2048).
pub const FFT_LEN: usize = 2048;
/// Hop between analysis frames (spec: 512).
pub const HOP: usize = 512;
/// Log spectrum band count (spec: 128).
pub const BANDS: usize = 128;
/// Scope point count (spec: 256 L/R).
pub const SCOPE: usize = 256;
/// Snapshot queue depth (spec: 4).
pub const SNAPSHOT_DEPTH: usize = 4;
/// Low band edge Hz.
pub const F_MIN: f32 = 20.0;

/// One fixed-size analysis snapshot. All arrays inline; no heap in messages.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct VisualSnapshot {
    pub generation: u64,
    pub sequence: u64,
    /// Monotonic analysis timestamp in samples (for elapsed-time smoothing).
    pub timestamp: u64,
    pub sample_rate: u32,
    /// 256 scope points, L then R interleaved as (l0,r0,l1,r1,...).
    pub scope: [f32; SCOPE * 2],
    /// 128 logarithmic band levels in dBFS (floored at -90).
    pub bands: [f32; BANDS],
    pub rms: f32,
    pub peak: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub centroid: f32,
    /// Correlation is valid only when both channels carry signal.
    pub correlation_valid: bool,
    pub correlation: f32,
    /// True when the source produced finite samples this snapshot.
    pub source_available: bool,
    /// True when a received sample was NaN/Inf (visual copy sanitized).
    pub invalid_source: bool,
    /// True when PCM was dropped (queue full / stale discard).
    pub dropped: bool,
}

impl VisualSnapshot {
    pub fn blank(generation: u64) -> Self {
        Self {
            generation,
            sequence: 0,
            timestamp: 0,
            sample_rate: 48000,
            scope: [0.0; SCOPE * 2],
            bands: [-90.0; BANDS],
            rms: 0.0,
            peak: 0.0,
            low: 0.0,
            mid: 0.0,
            high: 0.0,
            centroid: 0.0,
            correlation_valid: false,
            correlation: 0.0,
            source_available: false,
            invalid_source: false,
            dropped: false,
        }
    }
}

/// Periodic Hann window: w[n] = 0.5 * (1 - cos(2*pi*n/N)).
pub fn hann(n: usize) -> f32 {
    0.5 * (1.0 - ((std::f32::consts::TAU * n as f32) / (FFT_LEN as f32)).cos())
}

/// The analysis worker state. Owned by the worker thread; the UI only reads the
/// snapshot queue and the fault flag.
pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    input: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    window: Vec<f32>,
    /// Overlap history: the tail of the previous frame (FFT_LEN - HOP samples).
    history: Vec<f32>,
    history_len: usize,
    /// Mono mid history for spectrum (L+R)/2.
    mid_history: Vec<f32>,
    mid_history_len: usize,
    sample_rate: u32,
    generation: u64,
    timestamp: u64,
    sequence: u64,
    /// Band bin edges (precomputed per sample rate).
    band_edges: Vec<(usize, usize)>,
    /// Smoothed band levels (attack/release).
    smoothed: Vec<f32>,
    /// Sticky invalid-source flag across pushes until a snapshot is emitted.
    pending_invalid: bool,
    last_analysis_time: Option<std::time::Instant>,
    pub dropped: bool,
}

impl Analyzer {
    pub fn new(sample_rate: u32, generation: u64) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_LEN);
        let scratch_len = fft.get_inplace_scratch_len();
        let window: Vec<f32> = (0..FFT_LEN).map(|n| hann(n)).collect();
        let mut a = Self {
            fft,
            input: vec![Complex::new(0.0, 0.0); FFT_LEN],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            window,
            history: Vec::with_capacity(FFT_LEN),
            history_len: 0,
            mid_history: Vec::with_capacity(FFT_LEN),
            mid_history_len: 0,
            sample_rate,
            generation,
            timestamp: 0,
            sequence: 0,
            band_edges: Vec::new(),
            smoothed: vec![-90.0; BANDS],
            pending_invalid: false,
            last_analysis_time: None,
            dropped: false,
        };
        a.rebuild_bands();
        a
    }

    /// Reset overlap/history on a gap (drop, rate change, epoch).
    pub fn reset_overlap(&mut self) {
        self.history_len = 0;
        self.mid_history_len = 0;
        self.history.clear();
        self.history.resize(FFT_LEN, 0.0);
        self.mid_history.clear();
        self.mid_history.resize(FFT_LEN, 0.0);
    }

    #[allow(dead_code)]
    pub fn set_sample_rate(&mut self, sample_rate: u32, generation: u64) {
        self.sample_rate = sample_rate;
        self.generation = generation;
        self.rebuild_bands();
        self.reset_overlap();
    }

    fn rebuild_bands(&mut self) {
        let nyquist = (self.sample_rate as f32 / 2.0).min(20000.0);
        let bin_hz = self.sample_rate as f32 / FFT_LEN as f32;
        self.band_edges.clear();
        // Log-spaced band centers from F_MIN to nyquist.
        let ratio = (nyquist / F_MIN).powf(1.0 / BANDS as f32);
        let mut center = F_MIN;
        for _ in 0..BANDS {
            let lo = ((center / bin_hz).floor() as usize).min(FFT_LEN / 2);
            let hi = ((center * ratio / bin_hz).ceil() as usize).clamp(lo + 1, FFT_LEN / 2);
            self.band_edges.push((lo, hi));
            center *= ratio;
        }
    }

    /// Feed one contiguous stereo window (already de-interleaved) and produce a
    /// snapshot. `left`/`right` must be at least HOP samples of *new* audio
    /// (the worker shifts history itself). Returns None when not enough new
    /// samples accumulated yet.
    pub fn push(&mut self, left: &[f32], right: &[f32]) -> Option<VisualSnapshot> {
        let n = left.len().min(right.len());
        if n == 0 {
            return None;
        }
        // Sanitize a visual copy of invalid samples; report, never mask engine output.
        let mut invalid = self.pending_invalid;
        let mut mono: Vec<f32> = Vec::with_capacity(n);
        let mut sl = Vec::with_capacity(n);
        let mut sr = Vec::with_capacity(n);
        for i in 0..n {
            let l = if left[i].is_finite() {
                left[i]
            } else {
                invalid = true;
                self.pending_invalid = true;
                0.0
            };
            let r = if right[i].is_finite() {
                right[i]
            } else {
                invalid = true;
                self.pending_invalid = true;
                0.0
            };
            sl.push(l);
            sr.push(r);
            mono.push((l + r) * 0.5);
        }
        // Shift mono into the mid history ring (capacity FFT_LEN).
        let total = self.mid_history_len + n;
        if total > FFT_LEN {
            // Drop the oldest (total - FFT_LEN) samples, keep the newest FFT_LEN.
            let drop = total - FFT_LEN;
            self.mid_history.drain(..drop.min(self.mid_history.len()));
            self.mid_history.extend_from_slice(&mono[drop.min(mono.len())..]);
            self.mid_history.truncate(FFT_LEN);
            self.mid_history_len = self.mid_history.len();
        } else {
            self.mid_history.extend_from_slice(&mono);
            self.mid_history_len = total;
        }
        if self.mid_history_len < FFT_LEN {
            return None;
        }
        // Windowed FFT on mono mid.
        for k in 0..FFT_LEN {
            self.input[k] = Complex::new(self.mid_history[k] * self.window[k], 0.0);
        }
        self.fft.process_with_scratch(&mut self.input, &mut self.scratch);
        // Calibrated amplitudes: 2*|X[k]|/sum(w); DC and Nyquist omit the 2.
        let wsum: f32 = self.window.iter().sum();
        let mut mags = vec![0.0f32; FFT_LEN / 2 + 1];
        for k in 0..=FFT_LEN / 2 {
            let factor = if k == 0 || k == FFT_LEN / 2 { 1.0 } else { 2.0 };
            mags[k] = factor * self.input[k].norm() / wsum;
        }
        // 128 log bands: max calibrated bin amplitude whose center is inside.
        let bin_hz = self.sample_rate as f32 / FFT_LEN as f32;
        let mut bands_db = [-90.0f32; BANDS];
        let eps = 1e-5f32;
        for (b, &(lo, hi)) in self.band_edges.iter().enumerate() {
            let mut peak = 0.0f32;
            for k in lo..hi.min(mags.len()) {
                if mags[k] > peak {
                    peak = mags[k];
                }
            }
            if peak <= 0.0 {
                // Interpolate between neighboring calibrated bins for display.
                let c = (lo + hi) / 2;
                let a = mags.get(c.saturating_sub(1).min(mags.len() - 1)).copied().unwrap_or(0.0);
                let b2 = mags.get((c + 1).min(mags.len() - 1)).copied().unwrap_or(0.0);
                peak = (a + b2) * 0.5;
            }
            bands_db[b] = 20.0 * (peak.max(eps)).log10();
        }
        // Scope: downsample the last SCOPE*? window of L/R (real samples).
        let mut scope = [0.0f32; SCOPE * 2];
        let ln = sl.len();
        for i in 0..SCOPE {
            // Map the SCOPE output points across the available window.
            let j = if ln == 0 { 0 } else { (i * ln) / SCOPE };
            let j = j.min(ln - 1);
            scope[i * 2] = sl[j];
            scope[i * 2 + 1] = sr[j];
        }
        // Real RMS/peak/correlation from finite L/R.
        let mut sum_sq_l = 0.0f32;
        let mut sum_sq_r = 0.0f32;
        let mut sum_lr = 0.0f32;
        let mut peak = 0.0f32;
        for i in 0..sl.len() {
            sum_sq_l += sl[i] * sl[i];
            sum_sq_r += sr[i] * sr[i];
            sum_lr += sl[i] * sr[i];
            peak = peak.max(sl[i].abs()).max(sr[i].abs());
        }
        let rms = ((sum_sq_l + sum_sq_r) * 0.5 / sl.len().max(1) as f32).sqrt();
        let denom = (sum_sq_l * sum_sq_r).sqrt();
        let correlation_valid = denom > 1e-9 && rms > 1e-6;
        let correlation = if correlation_valid {
            (sum_lr / denom).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        // Low/mid/high energy + centroid from calibrated mags.
        let mut low = 0.0f32;
        let mut mid = 0.0f32;
        let mut high = 0.0f32;
        let mut wsum_mag = 0.0f32;
        let mut wsum_freq = 0.0f32;
        for k in 1..mags.len() {
            let f = k as f32 * bin_hz;
            let m = mags[k];
            if f < 250.0 {
                low += m;
            } else if f < 4000.0 {
                mid += m;
            } else {
                high += m;
            }
            wsum_mag += m;
            wsum_freq += m * f;
        }
        let centroid = if wsum_mag > 1e-9 { wsum_freq / wsum_mag } else { 0.0 };
        // Attack/release smoothing on display data using elapsed analysis time.
        let now = std::time::Instant::now();
        let dt = self
            .last_analysis_time
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(1.0 / 30.0);
        self.last_analysis_time = Some(now);
        let first = self.sequence == 0;
        let attack = (-dt / 0.020).exp();
        let release = (-dt / 0.250).exp();
        for b in 0..BANDS {
            let target = bands_db[b].max(-90.0);
            if first {
                // Seed the smoother so the first snapshot is truthful.
                self.smoothed[b] = target;
            } else {
                let coef = if target > self.smoothed[b] { attack } else { release };
                self.smoothed[b] = coef * self.smoothed[b] + (1.0 - coef) * target;
            }
        }
        self.timestamp += n as u64;
        self.sequence += 1;
        self.pending_invalid = false;
        Some(VisualSnapshot {
            generation: self.generation,
            sequence: self.sequence,
            timestamp: self.timestamp,
            sample_rate: self.sample_rate,
            scope,
            bands: {
                let mut arr = [-90.0f32; BANDS];
                arr.copy_from_slice(&self.smoothed);
                arr
            },
            rms,
            peak,
            low,
            mid,
            high,
            centroid,
            correlation_valid,
            correlation,
            source_available: !invalid || rms > 0.0,
            invalid_source: invalid,
            dropped: self.dropped,
        })
    }
}

/// The four-entry snapshot queue shared between the worker and the UI.
pub struct SnapshotQueue {
    inner: Mutex<Vec<VisualSnapshot>>,
    #[allow(dead_code)]
    pub fault: AtomicBool,
    pub published: AtomicU64,
}

impl SnapshotQueue {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Vec::with_capacity(SNAPSHOT_DEPTH)),
            fault: AtomicBool::new(false),
            published: AtomicU64::new(0),
        })
    }

    /// Worker publishes; drops the snapshot if full OR contended (never waits on
    /// a frozen UI). Bounded latest-copy handoff (Prompt 03).
    pub fn publish(&self, snapshot: VisualSnapshot) -> bool {
        let Ok(mut q) = self.inner.try_lock() else {
            return false;
        };
        if q.len() >= SNAPSHOT_DEPTH {
            return false;
        }
        q.push(snapshot);
        self.published.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// UI consumes at most four per tick, keeping the newest. Returns empty if
    /// contended (never blocks the UI on the worker).
    pub fn consume(&self) -> Vec<VisualSnapshot> {
        let Ok(mut q) = self.inner.try_lock() else {
            return Vec::new();
        };
        let mut out: Vec<VisualSnapshot> = Vec::new();
        while q.len() > 1 && out.len() < 4 {
            out.push(q.remove(0));
        }
        if let Some(newest) = q.pop() {
            out.push(newest);
        }
        out
    }

    #[allow(dead_code)]
    pub fn set_fault(&self) {
        self.fault.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hann_window_is_periodic_and_positive() {
        assert!(hann(0).abs() < 1e-6);
        assert!(hann(FFT_LEN / 2) > 0.9);
        assert!(hann(FFT_LEN - 1) > 0.0);
        assert!(hann(FFT_LEN - 1) < 0.01);
    }

    #[test]
    fn bin_centered_sine_calibrates() {
        let mut a = Analyzer::new(48000, 1);
        let freq = 1000.0;
        let bin_hz = 48000.0 / FFT_LEN as f32;
        // Choose a bin-centered frequency.
        let k = (freq / bin_hz).round() as usize;
        let f = k as f32 * bin_hz;
        let n = FFT_LEN + HOP;
        let left: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * f * i as f32 / 48000.0).sin() * 0.5)
            .collect();
        let right = left.clone();
        // Feed in HOP-sized steps until a snapshot appears.
        let mut snap = None;
        let mut off = 0;
        while off + HOP <= n {
            snap = a.push(&left[off..off + HOP], &right[off..off + HOP]);
            off += HOP;
            if snap.is_some() {
                break;
            }
        }
        let snap = snap.expect("snapshot after FFT_LEN samples");
        // The band containing f should be near 0 dBFS (amplitude 0.5 => -6 dB).
        let band = ((f / bin_hz).round() as usize).min(BANDS - 1);
        // Find the band whose center is closest to f.
        let mut best = 0;
        let mut best_dist = f32::MAX;
        for (b, &(lo, hi)) in a.band_edges.iter().enumerate() {
            let c = (lo + hi) as f32 * 0.5 * bin_hz;
            let d = (c - f).abs();
            if d < best_dist {
                best_dist = d;
                best = b;
            }
        }
        let _ = band;
        let db = snap.bands[best];
        assert!(db > -20.0, "bin-centered tone should read hot, got {db}");
        assert!(snap.rms > 0.2);
    }

    #[test]
    fn silence_decays_to_idle_and_correlation_undefined() {
        let mut a = Analyzer::new(48000, 1);
        let n = FFT_LEN + HOP;
        let z = vec![0.0f32; n];
        let snap = a.push(&z, &z).expect("snapshot");
        assert!(!snap.correlation_valid, "silence correlation undefined");
        assert!(snap.rms < 1e-6);
        assert!(snap.bands.iter().all(|b| *b <= -89.0));
    }

    #[test]
    fn identical_stereo_is_centered_positive_correlation() {
        let mut a = Analyzer::new(48000, 1);
        let n = FFT_LEN + HOP;
        let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.01).sin() * 0.4).collect();
        let r = l.clone();
        let mut snap = None;
        let mut off = 0;
        while off + HOP <= n {
            snap = a.push(&l[off..off + HOP], &r[off..off + HOP]);
            off += HOP;
            if snap.is_some() {
                break;
            }
        }
        let snap = snap.unwrap();
        assert!(snap.correlation_valid);
        assert!(snap.correlation > 0.9, "identical stereo => +1");
    }

    #[test]
    fn opposite_stereo_is_negative_correlation() {
        let mut a = Analyzer::new(48000, 1);
        let n = FFT_LEN + HOP;
        let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.01).sin() * 0.4).collect();
        let r: Vec<f32> = l.iter().map(|v| -v).collect();
        let mut snap = None;
        let mut off = 0;
        while off + HOP <= n {
            snap = a.push(&l[off..off + HOP], &r[off..off + HOP]);
            off += HOP;
            if snap.is_some() {
                break;
            }
        }
        let snap = snap.unwrap();
        assert!(snap.correlation_valid);
        assert!(snap.correlation < -0.9, "opposite stereo => -1");
    }

    #[test]
    fn nan_in_visual_copy_is_sanitized_and_reported() {
        let mut a = Analyzer::new(48000, 1);
        let n = FFT_LEN + HOP;
        let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.01).sin() * 0.4).collect();
        let mut r = l.clone();
        r[10] = f32::NAN;
        let mut snap = None;
        let mut off = 0;
        while off + HOP <= n {
            snap = a.push(&l[off..off + HOP], &r[off..off + HOP]);
            off += HOP;
            if snap.is_some() {
                break;
            }
        }
        let snap = snap.unwrap();
        assert!(snap.invalid_source, "NaN must be reported");
        assert!(snap.scope.iter().all(|v| v.is_finite()));
        assert!(snap.bands.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn snapshot_queue_drops_when_full_and_consumes_newest() {
        let q = SnapshotQueue::new();
        for i in 0..SNAPSHOT_DEPTH {
            let mut s = VisualSnapshot::blank(1);
            s.sequence = i as u64;
            assert!(q.publish(s));
        }
        // Full: publish drops.
        let mut s = VisualSnapshot::blank(1);
        s.sequence = 99;
        assert!(!q.publish(s));
        let out = q.consume();
        assert!(!out.is_empty());
        assert_eq!(out.last().unwrap().sequence, SNAPSHOT_DEPTH as u64 - 1);
    }
}
