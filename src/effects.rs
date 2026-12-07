//! Stereo chorus + delay (Prompt 11). Preallocated per-rate lines, fractional
//! interpolation, bounded reset, ~20ms enable ramps, dry/wet linear mix. No
//! allocation in process; feedback never reaches 1; disabled effects keep wet
//! tails decaying while restoring dry unity.

/// Fractional read from a circular line at `idx - delay` (delay in samples).
fn read_frac(line: &[f32], idx: usize, delay: f32) -> f32 {
    let n = line.len();
    let pos = idx as f32 - delay;
    let i0 = ((pos.floor() as i64).rem_euclid(n as i64)) as usize;
    let i1 = (i0 + 1) % n;
    let fr = pos - pos.floor();
    line[i0] + (line[i1] - line[i0]) * fr
}

pub struct Chorus {
    line_l: Vec<f32>,
    line_r: Vec<f32>,
    idx: usize,
    phase: f32,
    enable: f32,
}

impl Chorus {
    pub fn new(rate: f32) -> Self {
        let len = (0.012 * rate) as usize + 4;
        Self { line_l: vec![0.0; len], line_r: vec![0.0; len], idx: 0, phase: 0.0, enable: 0.0 }
    }
    pub fn reset(&mut self) {
        self.line_l.fill(0.0);
        self.line_r.fill(0.0);
        self.idx = 0;
        self.phase = 0.0;
        self.enable = 0.0;
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, rate_hz: f32, depth: f32, mix: f32, on: bool, rate: f32) -> (f32, f32) {
        let ramp = 1.0 - (-1.0 / (rate * 0.020)).exp();
        self.enable += ((if on { 1.0 } else { 0.0 }) - self.enable) * ramp;
        let n = self.line_l.len();
        self.line_l[self.idx] = in_l;
        self.line_r[self.idx] = in_r;
        let excursion = depth * 0.003 * rate;
        let center = 0.0075 * rate;
        let dl = center + excursion * (2.0 * std::f32::consts::PI * self.phase).sin();
        let dr = center + excursion * (2.0 * std::f32::consts::PI * (self.phase + 0.25)).sin();
        let wet_l = read_frac(&self.line_l, self.idx, dl.max(1.0));
        let wet_r = read_frac(&self.line_r, self.idx, dr.max(1.0));
        self.phase = (self.phase + rate_hz / rate).fract();
        self.idx = (self.idx + 1) % n;
        let w = mix * self.enable;
        (in_l * (1.0 - w) + wet_l * w, in_r * (1.0 - w) + wet_r * w)
    }
}

pub struct Delay {
    line_l: Vec<f32>,
    line_r: Vec<f32>,
    idx: usize,
    enable: f32,
    smooth_time: f32,
}

impl Delay {
    pub fn new(rate: f32) -> Self {
        let len = (2.0 * rate) as usize + 4; // 2000 ms max
        Self { line_l: vec![0.0; len], line_r: vec![0.0; len], idx: 0, enable: 0.0, smooth_time: 0.375 * rate }
    }
    pub fn reset(&mut self) {
        self.line_l.fill(0.0);
        self.line_r.fill(0.0);
        self.idx = 0;
        self.enable = 0.0;
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, time_ms: f32, feedback: f32, mix: f32, on: bool, rate: f32) -> (f32, f32) {
        let ramp = 1.0 - (-1.0 / (rate * 0.020)).exp();
        self.enable += ((if on { 1.0 } else { 0.0 }) - self.enable) * ramp;
        // smooth time ~50ms to avoid reads of unwritten stale data jumps
        let target = (time_ms / 1000.0 * rate).clamp(1.0, (self.line_l.len() - 2) as f32);
        if self.enable < 0.01 && on {
            // snap on enable so the first echo lands at the requested time
            self.smooth_time = target;
        }
        self.smooth_time += (target - self.smooth_time) * (1.0 - (-1.0 / (rate * 0.050)).exp());
        let fb = feedback.clamp(0.0, 0.95);
        let n = self.line_l.len();
        let read_l = read_frac(&self.line_l, self.idx, self.smooth_time);
        let read_r = read_frac(&self.line_r, self.idx, self.smooth_time);
        // new input gated on enable; feedback tail preserved when disabled
        let wl = if on { in_l } else { 0.0 } + fb * read_l;
        let wr = if on { in_r } else { 0.0 } + fb * read_r;
        self.line_l[self.idx] = wl;
        self.line_r[self.idx] = wr;
        self.idx = (self.idx + 1) % n;
        let w = mix * self.enable;
        (in_l * (1.0 - w) + read_l * w, in_r * (1.0 - w) + read_r * w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_echo_ratio_and_no_early_output() {
        let mut d = Delay::new(48000.0);
        // impulse at t0; time 100ms -> first echo at 4800 samples
        let mut first_echo = 0.0;
        let mut second = 0.0;
        for i in 0..20000 {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = d.process(inp, inp, 100.0, 0.5, 1.0, true, 48000.0);
            if i == 4800 { first_echo = l; }
            if i == 9600 { second = l; }
            if i > 10 && i < 4000 { assert!(l.abs() < 1e-6, "no output before first echo"); }
        }
        assert!(first_echo > 0.4, "first echo {}", first_echo);
        assert!((second / first_echo - 0.5).abs() < 0.05, "feedback ratio {}", second / first_echo);
    }

    #[test]
    fn chorus_mix_zero_is_dry() {
        let mut c = Chorus::new(48000.0);
        for i in 0..1000 {
            let x = (i as f32 * 0.01).sin();
            let (l, r) = c.process(x, x, 0.5, 0.5, 0.0, true, 48000.0);
            assert!((l - x).abs() < 1e-6);
            assert!((r - x).abs() < 1e-6);
        }
    }

    #[test]
    fn chorus_detuned_produces_width() {
        let mut c = Chorus::new(48000.0);
        let mut diff = 0.0;
        for i in 0..4000 {
            let x = (i as f32 * 0.01).sin();
            let (l, r) = c.process(x, x, 0.5, 0.8, 0.5, true, 48000.0);
            diff += (l - r).abs();
        }
        assert!(diff > 0.01);
    }
}