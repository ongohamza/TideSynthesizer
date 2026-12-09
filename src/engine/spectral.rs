//! P13: Spectral FFT resynthesis processor (rustfft). Frame-based bin filtering
//! (low/high cut, band select) with preallocated plans/buffers; alloc-free
//! process_frame. Bypass (full band) is an FFT->IFFT identity round trip.

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

pub const N: usize = 1024;

/// Spectral processor: filters FFT bins between `low_bin` and `high_bin`
/// (inclusive), zeroing the rest. Full band (0..N/2) is identity.
pub struct SpectralProcessor {
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}
impl SpectralProcessor {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N);
        let ifft = planner.plan_fft_inverse(N);
        let scratch_len = fft.get_inplace_scratch_len().max(ifft.get_inplace_scratch_len());
        Self {
            fft,
            ifft,
            buf: vec![Complex::new(0.0, 0.0); N],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
        }
    }
    /// Process one frame of N samples. `low_bin`/`high_bin` select the retained
    /// band (0..=N/2). Alloc-free. Output written to `out` (len N).
    pub fn process_frame(&mut self, input: &[f32], out: &mut [f32], low_bin: usize, high_bin: usize) {
        let hi = high_bin.min(N / 2);
        let lo = low_bin.min(hi);
        for i in 0..N {
            self.buf[i] = Complex::new(input.get(i).copied().unwrap_or(0.0), 0.0);
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        // Zero bins outside [lo, hi] (and their conjugate mirrors).
        for k in 0..N {
            let bin = if k <= N / 2 { k } else { N - k };
            if bin < lo || bin > hi {
                self.buf[k] = Complex::new(0.0, 0.0);
            }
        }
        self.ifft.process_with_scratch(&mut self.buf, &mut self.scratch);
        let norm = 1.0 / N as f32;
        for i in 0..N {
            if let Some(o) = out.get_mut(i) {
                *o = self.buf[i].re * norm;
            }
        }
    }
}
impl Default for SpectralProcessor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, sr: f32) -> Vec<f32> {
        (0..N).map(|i| (std::f32::consts::TAU * freq * i as f32 / sr).sin()).collect()
    }
    fn energy(v: &[f32]) -> f32 {
        v.iter().map(|x| x * x).sum()
    }

    #[test]
    fn bypass_identity() {
        let mut p = SpectralProcessor::new();
        let input = sine(1000.0, 48000.0);
        let mut out = vec![0.0; N];
        p.process_frame(&input, &mut out, 0, N / 2);
        for i in 0..N {
            assert!((out[i] - input[i]).abs() < 1e-4, "bypass must be identity at {i}");
        }
    }

    #[test]
    fn low_cut_attenuates_high() {
        let mut p = SpectralProcessor::new();
        let sr = 48000.0;
        let input = sine(8000.0, sr); // bin ~170
        let mut out = vec![0.0; N];
        // Keep only bins 0..50 (~2.3 kHz) -> 8 kHz removed.
        p.process_frame(&input, &mut out, 0, 50);
        assert!(energy(&out) < energy(&input) * 0.05, "low cut must remove 8 kHz");
    }

    #[test]
    fn high_cut_attenuates_low() {
        let mut p = SpectralProcessor::new();
        let sr = 48000.0;
        let input = sine(200.0, sr); // bin ~4
        let mut out = vec![0.0; N];
        // Keep only bins 100..512 -> 200 Hz removed.
        p.process_frame(&input, &mut out, 100, N / 2);
        assert!(energy(&out) < energy(&input) * 0.05, "high cut must remove 200 Hz");
    }

    #[test]
    fn band_pass_keeps_center() {
        let mut p = SpectralProcessor::new();
        let sr = 48000.0;
        let input = sine(4000.0, sr); // bin ~85
        let mut out = vec![0.0; N];
        p.process_frame(&input, &mut out, 60, 120);
        assert!(energy(&out) > energy(&input) * 0.5, "band must keep 4 kHz");
    }

    #[test]
    fn output_bounded() {
        let mut p = SpectralProcessor::new();
        let input = sine(1000.0, 48000.0);
        let mut out = vec![0.0; N];
        p.process_frame(&input, &mut out, 0, N / 2);
        for x in &out {
            assert!(x.is_finite() && x.abs() < 2.0, "bounded: {x}");
        }
    }

    #[test]
    fn filtered_bounded() {
        // M1: filtering can raise peak (Gibbs); verify finite + bounded on a
        // square wave through a narrow band.
        let mut p = SpectralProcessor::new();
        let input: Vec<f32> = (0..N).map(|i| if (i / 64) % 2 == 0 { 1.0 } else { -1.0 }).collect();
        let mut out = vec![0.0; N];
        p.process_frame(&input, &mut out, 0, 24);
        for x in &out {
            assert!(x.is_finite() && x.abs() < 2.0, "filtered bounded: {x}");
        }
    }

    #[test]
    fn edge_cases() {
        let mut p = SpectralProcessor::new();
        let input = sine(1000.0, 48000.0);
        let mut out = vec![0.0; N];
        // single bin, DC-only, clamping (hi> N/2, lo>hi) must not panic.
        p.process_frame(&input, &mut out, 100, 100);
        p.process_frame(&input, &mut out, 0, 0);
        p.process_frame(&input, &mut out, 9999, 9999);
        p.process_frame(&input, &mut out, 200, 100);
        // short input zero-padded; short output must not panic.
        let short = vec![0.5; 8];
        let mut short_out = vec![0.0; 8];
        p.process_frame(&short, &mut short_out, 0, N / 2);
        for x in &out {
            assert!(x.is_finite());
        }
    }
}
