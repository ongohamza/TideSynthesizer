//! Precomputed bandlimited Bend+ warp tables (Prompt 07).
//!
//! Built OFF the audio thread (activation / worker) with the existing RustFFT.
//! For each bank frame and each of 17 warp steps (w = j/16), the base waveform is
//! phase-warped at high resolution (16384), FFT-bandlimited to a harmonic cap,
//! and downsampled to 2048. Runtime picks the largest cap that is safe for the
//! final subvoice pitch and bilinearly interpolates frame/warp. Immutable Arc
//! publication; never rebuilt or freed in the callback.
//!
//! Memory: FRAMES(7) * WARP_STEPS(17) * CAPS(4) * 2048 * 4 bytes ~= 3.9 MiB per
//! prepared set (shared immutable across instances at P18).

use crate::bank;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

pub const N: usize = 2048;
pub const HI_RES: usize = 16384;
pub const WARP_STEPS: usize = 17;
/// Harmonic caps (max retained harmonic). Runtime selects a safe one per pitch.
pub const CAPS: [usize; 4] = [8, 32, 128, 256];

/// Immutable prepared warp table grid: [frame][warp_step][cap].
pub struct WarpTables {
    pub grid: Vec<[[f32; N]; CAPS.len()]>, // index = frame*WARP_STEPS + warp
    pub frames: usize,
}

impl WarpTables {
    pub fn table(&self, frame: usize, warp: usize, cap: usize) -> &[f32; N] {
        &self.grid[frame * WARP_STEPS + warp][cap]
    }

    /// Largest cap index whose harmonic cap is safe for `freq` at `sample_rate`.
    /// Largest safe cap index, or None when even the fundamental is unsafe
    /// (runtime must ramp that subvoice to silence, never alias).
    pub fn safe_cap(&self, freq: f32, sample_rate: f32) -> Option<usize> {
        let max_harm = (0.45 * sample_rate / freq.max(1.0)).floor() as usize;
        let mut best = None;
        for (i, &c) in CAPS.iter().enumerate() {
            if c <= max_harm {
                best = Some(i);
            }
        }
        best
    }
}

/// Build the prepared grid from the base (seed) tables. Off-RT only.
pub fn build(base: &[[f32; N]]) -> Arc<WarpTables> {
    let frames = base.len();
    let mut planner = FftPlanner::new();
    let fft: Arc<dyn Fft<f32>> = planner.plan_fft_forward(HI_RES);
    let ifft: Arc<dyn Fft<f32>> = planner.plan_fft_inverse(HI_RES);
    let mut grid = Vec::with_capacity(frames * WARP_STEPS);
    let mut scratch = vec![rustfft::num_complex::Complex::new(0.0, 0.0); fft.get_inplace_scratch_len().max(ifft.get_inplace_scratch_len())];
    for f in 0..frames {
        for j in 0..WARP_STEPS {
            let w = j as f32 / (WARP_STEPS - 1) as f32;
            // High-resolution warped waveform.
            let mut buf: Vec<rustfft::num_complex::Complex<f32>> = (0..HI_RES)
                .map(|k| {
                    let p = k as f32 / HI_RES as f32;
                    let q = crate::oscillator::warp_phase(p, w);
                    let x = q * N as f32;
                    let a = x as usize % N;
                    let b = (a + 1) % N;
                    let v = base[f][a] + (base[f][b] - base[f][a]) * x.fract();
                    rustfft::num_complex::Complex::new(v, 0.0)
                })
                .collect();
            fft.process_with_scratch(&mut buf, &mut scratch);
            let mut caps = [[0.0f32; N]; CAPS.len()];
            for (ci, &cap) in CAPS.iter().enumerate() {
                let mut spec = buf.clone();
                // Zero bins above the cap (and mirror negative freqs).
                for k in 0..HI_RES {
                    let harm = if k <= HI_RES / 2 { k } else { HI_RES - k };
                    if harm > cap {
                        spec[k] = rustfft::num_complex::Complex::new(0.0, 0.0);
                    }
                }
                ifft.process_with_scratch(&mut spec, &mut scratch);
                let scale = 1.0 / HI_RES as f32;
                for s in 0..N {
                    let v = spec[s * (HI_RES / N)].re * scale;
                    caps[ci][s] = if v.is_finite() { v } else { 0.0 };
                }
            }
            grid.push(caps);
        }
    }
    Arc::new(WarpTables { grid, frames })
}

/// Bilinear sample over frame/warp at a safe cap. `pos`,`warp` in 0..1.
pub fn sample(t: &WarpTables, pos: f32, warp: f32, cap: usize, phase: f32) -> f32 {
    let fi = pos.clamp(0., 1.) * (t.frames - 1) as f32;
    let f0 = fi as usize;
    let f1 = (f0 + 1).min(t.frames - 1);
    let ff = fi.fract();
    let wi = warp.clamp(0., 1.) * (WARP_STEPS - 1) as f32;
    let w0 = wi as usize;
    let w1 = (w0 + 1).min(WARP_STEPS - 1);
    let wf = wi.fract();
    let x = phase.fract() * N as f32;
    let a = x as usize % N;
    let b = (a + 1) % N;
    let fr = x.fract();
    let read = |f: usize, w: usize| {
        let t = t.table(f, w, cap);
        t[a] + (t[b] - t[a]) * fr
    };
    let top = read(f0, w0) + (read(f0, w1) - read(f0, w0)) * wf;
    let bot = read(f1, w0) + (read(f1, w1) - read(f1, w0)) * wf;
    top + (bot - top) * ff
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Vec<[f32; N]> {
        let mut v = vec![[0.; N]; bank::COUNT];
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            for (idx, t) in v.iter_mut().enumerate() { t[i] = bank::sample(idx, a); }
        }
        v
    }
    #[test]
    fn zero_warp_high_cap_matches_base() {
        let b = base();
        let t = build(&b);
        // cap=256 retains all seed harmonics (<=5) -> equals base frame.
        for f in 0..b.len() {
            let tbl = t.table(f, 0, CAPS.len() - 1);
            for s in 0..N {
                assert!((tbl[s] - b[f][s]).abs() < 1e-4, "frame {} sample {}", f, s);
            }
        }
    }
    #[test]
    fn safe_cap_never_exceeds_nyquist_fraction() {
        let b = base();
        let t = build(&b);
        for freq in [100.0, 1000.0, 5000.0, 10000.0, 20000.0] {
            match t.safe_cap(freq, 48000.) {
                Some(i) => {
                    let c = CAPS[i];
                    assert!((c as f32) <= 0.45 * 48000. / freq, "cap {} unsafe for {}", c, freq);
                }
                None => assert!(freq > 0.45 * 48000. / 8.0, "none only when unsafe"),
            }
        }
    }
}