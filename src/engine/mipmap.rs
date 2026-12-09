//! Per-band bandlimited wavetable mipmaps (Serum-2 parity P3).
//!
//! For each bank frame, precompute harmonic-limited versions at descending caps
//! (off-RT, rustfft). At runtime the oscillator picks the largest cap that is
//! safe for the subvoice pitch (≤ 0.45·rate/freq) and morphs within that level.
//! This replaces the old `inc*5` sine-fallback guard: high notes stay bandlimited
//! (no aliasing, no collapse to frame 0). Builds are off-RT; runtime selection is
//! a few comparisons (alloc-free).

use super::N;
use rustfft::{FftPlanner, num_complex::Complex};
use std::sync::Arc;

/// Descending harmonic caps. Index 0 = richest, last = fundamental only.
pub const MIP_CAPS: [usize; 9] = [256, 128, 64, 32, 16, 8, 4, 2, 1];

/// Bandlimited frame sets: `levels[cap_idx]` holds every frame limited to
/// `MIP_CAPS[cap_idx]` harmonics. Frame count/order matches the source bank.
pub struct Mipmaps {
    pub levels: Vec<Arc<[[f32; N]]>>,
}

impl Mipmaps {
    /// Build mipmaps from base frames (off-RT). One forward FFT per frame, then
    /// one inverse FFT per (frame, cap) with harmonics above the cap zeroed.
    pub fn build(frames: &[[f32; N]]) -> Arc<Mipmaps> {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(N);
        let ifft = planner.plan_fft_inverse(N);
        let mut scratch = vec![
            Complex::new(0.0, 0.0);
            fft.get_inplace_scratch_len().max(ifft.get_inplace_scratch_len())
        ];
        let spectra: Vec<Vec<Complex<f32>>> = frames
            .iter()
            .map(|f| {
                let mut buf: Vec<Complex<f32>> =
                    f.iter().map(|&s| Complex::new(s, 0.0)).collect();
                fft.process_with_scratch(&mut buf, &mut scratch);
                buf
            })
            .collect();
        let mut levels = Vec::with_capacity(MIP_CAPS.len());
        for &cap in MIP_CAPS.iter() {
            let mut level = Vec::with_capacity(frames.len());
            for spec in &spectra {
                let mut buf = spec.clone();
                for k in 0..N {
                    let keep = (k >= 1 && k <= cap) || (k >= N - cap && k <= N - 1);
                    if !keep {
                        buf[k] = Complex::new(0.0, 0.0);
                    }
                }
                ifft.process_with_scratch(&mut buf, &mut scratch);
                let mut frame = [0.0f32; N];
                for i in 0..N {
                    frame[i] = buf[i].re / N as f32;
                }
                level.push(frame);
            }
            levels.push(Arc::from(level.into_boxed_slice()));
        }
        Arc::new(Mipmaps { levels })
    }

    /// Largest cap index safe for `freq` at `rate`; None when even the
    /// fundamental exceeds the safe band (caller ramps that subvoice down).
    pub fn cap_for(&self, freq: f32, rate: f32) -> Option<usize> {
        let max_harm = (0.45 * rate / freq.max(1.0)).floor() as isize;
        if max_harm < 1 {
            return None;
        }
        for (i, &c) in MIP_CAPS.iter().enumerate() {
            if (c as isize) <= max_harm {
                return Some(i);
            }
        }
        Some(MIP_CAPS.len() - 1)
    }

    /// Frames at a cap level (same frame count/order as the source bank).
    pub fn frames_at(&self, cap_idx: usize) -> &[[f32; N]] {
        &self.levels[cap_idx.min(self.levels.len() - 1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saw() -> [f32; N] {
        let mut t = [0.0f32; N];
        for i in 0..N {
            t[i] = 2.0 * i as f32 / N as f32 - 1.0;
        }
        t
    }

    fn harmonic_energy(frame: &[f32; N], above: usize) -> f32 {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(N);
        let mut buf: Vec<Complex<f32>> = frame.iter().map(|&s| Complex::new(s, 0.0)).collect();
        fft.process(&mut buf);
        let mut e = 0.0;
        for k in (above + 1)..(N / 2) {
            e += buf[k].norm_sqr();
        }
        e
    }

    #[test]
    fn mipmap_removes_high_harmonics() {
        let m = Mipmaps::build(&[saw()]);
        // cap 8 level (index 5): energy above harmonic 8 ~ 0
        let cap8 = &m.frames_at(5)[0];
        let e = harmonic_energy(cap8, 8);
        assert!(e < 1e-3, "cap-8 frame still has HF energy {e}");
        // richest level keeps much more HF
        let rich = &m.frames_at(0)[0];
        assert!(harmonic_energy(rich, 8) > 1.0);
    }

    #[test]
    fn mipmap_cap_selection_nyquist() {
        let m = Mipmaps::build(&[saw()]);
        // 440 Hz @48k → max_harm 49 → cap 32 (index 3)
        assert_eq!(m.cap_for(440.0, 48000.0), Some(3));
        // 10 kHz → max_harm 2.16 → cap 2 (index 7)
        assert_eq!(m.cap_for(10000.0, 48000.0), Some(7));
        // 30 kHz → max_harm < 1 → None
        assert_eq!(m.cap_for(30000.0, 48000.0), None);
        // low note → richest cap
        assert_eq!(m.cap_for(50.0, 48000.0), Some(0));
    }

    #[test]
    fn mipmap_levels_finite_and_matching_count() {
        let frames = vec![saw(), saw()];
        let m = Mipmaps::build(&frames);
        assert_eq!(m.levels.len(), MIP_CAPS.len());
        for lv in &m.levels {
            assert_eq!(lv.len(), 2);
            for f in lv.iter() {
                for &s in f.iter() {
                    assert!(s.is_finite());
                }
            }
        }
    }
}
