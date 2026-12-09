//! P12: Granular grain engine — deterministic seeded grain scheduling with a
//! fixed pool, Hann window, scan advance and per-grain pitch randomization.
//! Alloc-free process; sample data is a shared Arc preloaded off-RT.

use std::sync::Arc;
use crate::engine::content::SampleData;

/// Hann window in [0,1] over a grain of `len` samples at `age`. Closes to 0 at
/// the final sample (age = len-1); len==1 is a single unity sample.
pub fn hann(age: usize, len: usize) -> f32 {
    if len == 0 {
        return 0.0;
    }
    if len == 1 {
        return 1.0;
    }
    let x = age as f32 / (len - 1) as f32;
    0.5 * (1.0 - (std::f32::consts::TAU * x).cos())
}

#[derive(Clone, Copy)]
struct Grain {
    active: bool,
    pos: f64,
    len: usize,
    age: usize,
    pitch: f64,
}
impl Default for Grain {
    fn default() -> Self {
        Self { active: false, pos: 0.0, len: 0, age: 0, pitch: 1.0 }
    }
}

const POOL: usize = 32;

/// Deterministic granular engine. `density` is grains/second; `length` grain
/// duration in source samples; scan advances `scan_inc` source samples/output
/// sample. Per-grain pitch/position jitter is seeded (reproducible).
#[derive(Clone)]
pub struct GrainEngine {
    data: Arc<SampleData>,
    grains: [Grain; POOL],
    density: f32,
    length: usize,
    scan: f64,
    scan_inc: f64,
    sched: f64,
    rng: u32,
    sr: f32,
    frames: usize,
}
impl GrainEngine {
    pub fn new(data: Arc<SampleData>, density: f32, length: usize, scan_inc: f64, sr: f32, seed: u32) -> Self {
        let frames = data.samples.len() / data.channels.max(1) as usize;
        let sr = sr.max(1.0);
        // I1: reject non-finite density and cap to the sample rate (bounds spawns).
        let density = if density.is_finite() { density.clamp(0.0, sr) } else { 0.0 };
        let scan_inc = if scan_inc.is_finite() { scan_inc } else { 0.0 };
        Self {
            data,
            grains: [Grain::default(); POOL],
            density,
            length: length.max(1),
            scan: 0.0,
            scan_inc,
            sched: 0.0,
            rng: seed.wrapping_mul(2654435761).max(1),
            sr,
            frames,
        }
    }
    fn rand01(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.rng >> 8) & 0xFFFF) as f32 / 65535.0
    }
    fn spawn(&mut self) {
        let jitter = (self.rand01() - 0.5) * self.length as f32 * 0.5;
        let pitch = 1.0 + ((self.rand01() - 0.5) * 0.1) as f64;
        let pos = (self.scan + jitter as f64).clamp(0.0, (self.frames.saturating_sub(1)) as f64);
        if let Some(g) = self.grains.iter_mut().find(|g| !g.active) {
            g.active = true;
            g.pos = pos;
            g.len = self.length;
            g.age = 0;
            g.pitch = pitch;
        }
    }
    /// One output sample. Alloc-free.
    pub fn process(&mut self) -> f32 {
        self.sched += (self.density / self.sr) as f64;
        while self.sched >= 1.0 {
            self.sched -= 1.0;
            self.spawn();
        }
        let data = &self.data;
        let frames = self.frames;
        let ch = data.channels.max(1) as usize;
        let mut out = 0.0;
        for g in self.grains.iter_mut() {
            if !g.active {
                continue;
            }
            out += read_at(data, frames, ch, g.pos) * hann(g.age, g.len);
            g.pos += g.pitch;
            g.age += 1;
            if g.age >= g.len {
                g.active = false;
            }
        }
        self.scan += self.scan_inc;
        // I3: normalize by effective overlap (capped at the pool size) so level
        // stays monotonic with density and bounded.
        let overlap = (self.density * self.length as f32 / self.sr).min(POOL as f32).max(1.0);
        out / overlap.sqrt()
    }
    pub fn scan(&self) -> f64 {
        self.scan
    }
}

fn read_at(data: &SampleData, frames: usize, ch: usize, pos: f64) -> f32 {
    if frames == 0 {
        return 0.0;
    }
    let p = pos.clamp(0.0, (frames - 1) as f64);
    let i0 = p.floor() as usize;
    let i1 = (i0 + 1).min(frames - 1);
    let fr = (p - i0 as f64) as f32;
    let mut a = 0.0;
    let mut b = 0.0;
    for c in 0..ch {
        a += data.samples[i0 * ch + c];
        b += data.samples[i1 * ch + c];
    }
    (a / ch as f32) * (1.0 - fr) + (b / ch as f32) * fr
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(frames: usize) -> Arc<SampleData> {
        let v = (0..frames).map(|i| (std::f64::consts::TAU * 5.0 * i as f64 / frames as f64).sin() as f32).collect();
        Arc::new(SampleData { sample_rate: 48000, channels: 1, samples: v })
    }

    #[test]
    fn hann_window_shape() {
        assert!(hann(0, 100).abs() < 1e-6);
        assert!((hann(50, 101) - 1.0).abs() < 1e-5); // peak at age=(len-1)/2
        assert!(hann(100, 101).abs() < 1e-5); // closes at final sample
        assert_eq!(hann(0, 1), 1.0); // single-sample grain unity
        for a in 0..=100 {
            let w = hann(a, 100);
            assert!((0.0..=1.0001).contains(&w), "hann bounded: {w}");
        }
        assert_eq!(hann(0, 0), 0.0);
    }

    #[test]
    fn determinism_same_seed() {
        let d = data(2000);
        let mut a = GrainEngine::new(d.clone(), 50.0, 200, 1.0, 48000.0, 42);
        let mut b = GrainEngine::new(d, 50.0, 200, 1.0, 48000.0, 42);
        for _ in 0..3000 {
            assert_eq!(a.process().to_bits(), b.process().to_bits(), "same seed must be identical");
        }
    }

    #[test]
    fn different_seed_differs() {
        let d = data(2000);
        let mut a = GrainEngine::new(d.clone(), 50.0, 200, 1.0, 48000.0, 1);
        let mut b = GrainEngine::new(d, 50.0, 200, 1.0, 48000.0, 2);
        let mut diff = false;
        for _ in 0..3000 {
            if a.process().to_bits() != b.process().to_bits() { diff = true; }
        }
        assert!(diff, "different seeds must differ");
    }

    #[test]
    fn scan_advances_and_bounded() {
        let d = data(2000);
        let mut e = GrainEngine::new(d, 30.0, 150, 2.0, 48000.0, 7);
        for i in 0..4000 {
            let s = e.process();
            assert!(s.is_finite() && s.abs() < 4.0, "granular bounded at {i}: {s}");
        }
        assert!((e.scan() - 8000.0).abs() < 1e-6, "scan must advance: {}", e.scan());
    }

    #[test]
    fn density_zero_is_silent() {
        let d = data(2000);
        let mut e = GrainEngine::new(d, 0.0, 150, 1.0, 48000.0, 7);
        for _ in 0..1000 {
            assert_eq!(e.process(), 0.0, "zero density must be silent");
        }
    }
}
