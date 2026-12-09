//! P10: Sub oscillator shapes + noise generators + master tuning law.
//! Alloc-free, deterministic per voice. Sub shapes are phase-based; noise uses a
//! per-voice LCG (white), a pink filter (−3 dB/oct) and a leaky integrator (brown,
//! −6 dB/oct). Master tuning references A4 in 430–450 Hz.

/// Sub oscillator shapes (Serum SubOsc; kRoundRect = Rounded Rect).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubShape {
    #[default]
    Sine,
    RoundedRect,
    Triangle,
    Square,
    Saw,
}

impl SubShape {
    pub fn from_index(i: u8) -> Self {
        match i { 1 => Self::RoundedRect, 2 => Self::Triangle, 3 => Self::Square, 4 => Self::Saw, _ => Self::Sine }
    }
    /// One sample at phase [0,1). Bounded [-1,1].
    pub fn sample(self, phase: f32) -> f32 {
        let p = phase.fract();
        match self {
            SubShape::Sine => (std::f32::consts::TAU * p).sin(),
            SubShape::RoundedRect => {
                // Square with rounded (tanh-softened) edges.
                (4.0 * (std::f32::consts::TAU * p).sin()).tanh() / (4.0_f32).tanh()
            }
            SubShape::Triangle => 4.0 * (p - 0.5).abs() - 1.0,
            SubShape::Square => if p < 0.5 { 1.0 } else { -1.0 },
            SubShape::Saw => 2.0 * p - 1.0,
        }
    }
}

/// Noise color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseColor {
    #[default]
    White,
    Pink,
    Brown,
}
impl NoiseColor {
    pub fn from_index(i: u8) -> Self {
        match i { 1 => Self::Pink, 2 => Self::Brown, _ => Self::White }
    }
}

/// Per-voice noise generator (deterministic LCG; no global RNG contention).
#[derive(Debug, Clone, Copy)]
pub struct NoiseGen {
    state: u32,
    pub color: NoiseColor,
    // Pink filter state (3 one-pole sections approximating −3 dB/oct).
    pink: [f32; 3],
    // Brown leaky integrator.
    brown: f32,
}
impl Default for NoiseGen {
    fn default() -> Self {
        Self { state: 1, color: NoiseColor::White, pink: [0.0; 3], brown: 0.0 }
    }
}
impl NoiseGen {
    pub fn new(seed: u32, color: NoiseColor) -> Self {
        Self { state: seed.wrapping_mul(2654435761).max(1), color, pink: [0.0; 3], brown: 0.0 }
    }
    fn white(&mut self) -> f32 {
        // Numerical Recipes LCG.
        self.state = self.state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.state >> 8) & 0xFFFF) as f32 / 32768.0 - 1.0
    }
    pub fn next(&mut self) -> f32 {
        let w = self.white();
        match self.color {
            NoiseColor::White => w,
            NoiseColor::Pink => {
                // Paul Kellet pink filter (−3 dB/oct approx).
                self.pink[0] = 0.99886 * self.pink[0] + w * 0.0555179;
                self.pink[1] = 0.99332 * self.pink[1] + w * 0.0750759;
                self.pink[2] = 0.96900 * self.pink[2] + w * 0.1538520;
                let out = self.pink[0] + self.pink[1] + self.pink[2] + w * 0.5362;
                (out * 0.11).clamp(-1.0, 1.0)
            }
            NoiseColor::Brown => {
                self.brown = (self.brown + w * 0.02).clamp(-1.0, 1.0);
                self.brown
            }
        }
    }
    pub fn reset(&mut self) {
        self.pink = [0.0; 3];
        self.brown = 0.0;
    }
}

/// Master tuning law: A4 reference 430–450 Hz (default 440). Returns the
/// frequency ratio relative to 440 Hz tuning. (Wiring into the engine frequency
/// path + a master-tuning param is tracked P10b.)
#[allow(dead_code)]
pub fn tuning_ratio(tuning_hz: f32) -> f32 {
    (tuning_hz.clamp(430.0, 450.0)) / 440.0
}

/// Note frequency with master tuning: A4=69 -> tuning_hz. (P10b wiring.)
#[allow(dead_code)]
pub fn note_freq(key: u8, tuning_hz: f32) -> f32 {
    tuning_hz.clamp(430.0, 450.0) * 2.0_f32.powf((key as f32 - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_shapes_periodic_bounded() {
        for s in [SubShape::Sine, SubShape::RoundedRect, SubShape::Triangle, SubShape::Square, SubShape::Saw] {
            for i in 0..1000 {
                let p = i as f32 / 1000.0;
                let a = s.sample(p);
                let b = s.sample(p + 1.0);
                assert!(a.is_finite() && a.abs() <= 1.001, "{s:?} bounded at {p}: {a}");
                assert!((a - b).abs() < 1e-4, "{s:?} periodic at {p}");
            }
        }
    }

    #[test]
    fn sub_sine_matches_sin() {
        for i in 0..100 {
            let p = i as f32 / 100.0;
            assert!((SubShape::Sine.sample(p) - (std::f32::consts::TAU * p).sin()).abs() < 1e-5);
        }
    }

    fn noise_low_high_ratio(color: NoiseColor) -> f32 {
        // RMS energy below 200 Hz vs above 4 kHz (one-pole LP / HP).
        let mut g = NoiseGen::new(12345, color);
        let a_lp = 1.0 - (-std::f32::consts::TAU * 200.0 / 48000.0).exp();
        let a_hp = 1.0 - (-std::f32::consts::TAU * 4000.0 / 48000.0).exp();
        let mut lp = 0.0f32;
        let mut hp = 0.0f32;
        let mut prev = 0.0f32;
        let mut low_e = 0.0f32;
        let mut high_e = 0.0f32;
        for _ in 0..48000 {
            let x = g.next();
            lp += a_lp * (x - lp);
            hp = a_hp * (hp + x - prev);
            prev = x;
            low_e += lp * lp;
            high_e += hp * hp;
        }
        low_e / high_e.max(1e-9)
    }

    #[test]
    fn noise_white_is_bounded() {
        for color in [NoiseColor::White, NoiseColor::Pink, NoiseColor::Brown] {
            let mut g = NoiseGen::new(1, color);
            for _ in 0..20000 {
                let x = g.next();
                assert!(x.is_finite() && x.abs() <= 1.001, "{color:?} bounded: {x}");
            }
        }
    }

    #[test]
    fn noise_pink_brown_more_low_energy() {
        let w = noise_low_high_ratio(NoiseColor::White);
        let p = noise_low_high_ratio(NoiseColor::Pink);
        let b = noise_low_high_ratio(NoiseColor::Brown);
        assert!(p > w, "pink must tilt low vs white: pink {p} white {w}");
        assert!(b > p, "brown must tilt lower than pink: brown {b} pink {p}");
    }

    #[test]
    fn tuning_law() {
        assert!((tuning_ratio(440.0) - 1.0).abs() < 1e-6);
        assert!((tuning_ratio(442.0) - 442.0 / 440.0).abs() < 1e-6);
        assert!((note_freq(69, 440.0) - 440.0).abs() < 1e-3);
        assert!((note_freq(69, 442.0) - 442.0).abs() < 1e-3);
        assert!((note_freq(57, 440.0) - 220.0).abs() < 1e-3); // A3
        assert!((tuning_ratio(1000.0) - 450.0 / 440.0).abs() < 1e-6); // clamped
    }
}
