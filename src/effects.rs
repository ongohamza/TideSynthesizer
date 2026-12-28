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
    pub fn tail_samples(&self) -> u32 {
        if self.enable > 0.01 {
            // feedback decay to -100dB: n = ln(1e-5)/ln(fb) echoes * delay
            let fb = 0.5f32;
            let echoes = (1.0e-5f32).ln() / fb.ln();
            ((self.smooth_time * echoes).min(30.0 * 48000.0)) as u32
        } else { 0 }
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
/// Stereo Schroeder reverb (Prompt 12): four parallel feedback combs/channel then
/// two serial allpasses/channel. Reference lengths at 44.1k scaled by sr/44100.
/// Size -> RT60 = 0.25*40^size s; comb fb = 10^(-3*delay_s/RT60) clamped <1.
/// Damping fc = 18000*(1000/18000)^damp, one-pole LP in each comb feedback.
/// Comb sum normalized by 4 with documented conservative wet gain 0.5.
/// Allpass g=0.5: y = d - g*x; store x + g*y (true allpass). Separate L/R states.
/// Buffers allocated off-RT; no resizing for Size. Bounded reset. Denormal/finite guards.
pub struct Reverb {
    comb_l: [Vec<f32>; 4],
    comb_r: [Vec<f32>; 4],
    comb_len_l: [usize; 4],
    comb_len_r: [usize; 4],
    comb_idx: [usize; 4],
    comb_idx_r: [usize; 4],
    lp_l: [f32; 4],
    lp_r: [f32; 4],
    ap_l: [Vec<f32>; 2],
    ap_r: [Vec<f32>; 2],
    ap_len_l: [usize; 2],
    ap_len_r: [usize; 2],
    ap_idx: [usize; 2],
    ap_idx_r: [usize; 2],
    enable: f32,
    smooth_size: f32,
    smooth_damp: f32,
    energy: f32,
    rt60: f32,
    rate: f32,
}

const COMB_L: [usize; 4] = [1116, 1188, 1277, 1356];
const AP_L: [usize; 2] = [556, 441];
const STEREO_SPREAD: usize = 23;
const WET_GAIN: f32 = 0.5;
const ALLPASS_G: f32 = 0.5;
const TAIL_THRESHOLD: f32 = 1.0e-5; // ~-100 dB
const TAIL_CAP_S: f32 = 30.0;

impl Reverb {
    pub fn new(rate: f32) -> Self {
        let scale = rate / 44100.0;
        let mut comb_len_l = [0usize; 4];
        let mut comb_len_r = [0usize; 4];
        let mut comb_l = [vec![], vec![], vec![], vec![]];
        let mut comb_r = [vec![], vec![], vec![], vec![]];
        for i in 0..4 {
            comb_len_l[i] = ((COMB_L[i] as f32 * scale).round() as usize).max(1);
            comb_len_r[i] = (((COMB_L[i] + STEREO_SPREAD) as f32 * scale).round() as usize).max(1);
            comb_l[i] = vec![0.0; comb_len_l[i]];
            comb_r[i] = vec![0.0; comb_len_r[i]];
        }
        let mut ap_len_l = [0usize; 2];
        let mut ap_len_r = [0usize; 2];
        let mut ap_l = [vec![], vec![]];
        let mut ap_r = [vec![], vec![]];
        for i in 0..2 {
            ap_len_l[i] = ((AP_L[i] as f32 * scale).round() as usize).max(1);
            ap_len_r[i] = (((AP_L[i] + STEREO_SPREAD) as f32 * scale).round() as usize).max(1);
            ap_l[i] = vec![0.0; ap_len_l[i]];
            ap_r[i] = vec![0.0; ap_len_r[i]];
        }
        Self {
            comb_l, comb_r, comb_len_l, comb_len_r, comb_idx: [0; 4], comb_idx_r: [0; 4],
            lp_l: [0.0; 4], lp_r: [0.0; 4],
            ap_l, ap_r, ap_len_l, ap_len_r, ap_idx: [0; 2], ap_idx_r: [0; 2],
            enable: 0.0, smooth_size: 0.5, smooth_damp: 0.5, energy: 0.0,
            rt60: 0.25 * 40f32.powf(0.5), rate,
        }
    }
    pub fn reset(&mut self) {
        for i in 0..4 { self.comb_l[i].fill(0.0); self.comb_r[i].fill(0.0); }
        for i in 0..2 { self.ap_l[i].fill(0.0); self.ap_r[i].fill(0.0); }
        self.comb_idx = [0; 4];
        self.comb_idx_r = [0; 4];
        self.ap_idx = [0; 2];
        self.ap_idx_r = [0; 2];
        self.lp_l = [0.0; 4];
        self.lp_r = [0.0; 4];
        self.enable = 0.0;
        self.energy = 0.0;
    }
    /// Estimated remaining finite tail in samples (0 when below threshold).
    pub fn tail_samples(&self) -> u32 {
        if self.energy > TAIL_THRESHOLD || self.enable > 0.01 {
            ((self.rt60 * 1.5).min(TAIL_CAP_S) * self.rate) as u32
        } else {
            0
        }
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, size: f32, damp: f32, mix: f32, on: bool, rate: f32) -> (f32, f32) {
        self.process_synced(in_l, in_r, size, damp, mix, on, rate, None)
    }

    /// As [`Reverb::process`], but with an optional tempo-synced RT60 target in
    /// seconds (when `Some`, `size` is ignored and the decay time snaps to the
    /// note length). The RT60 is smoothed like size so tempo/division changes
    /// never zipper.
    #[allow(clippy::too_many_arguments)]
    pub fn process_synced(&mut self, in_l: f32, in_r: f32, size: f32, damp: f32, mix: f32, on: bool, rate: f32, rt60_override: Option<f32>) -> (f32, f32) {
        let ramp = 1.0 - (-1.0 / (rate * 0.020)).exp();
        self.enable += ((if on { 1.0 } else { 0.0 }) - self.enable) * ramp;
        let sr_tau = 1.0 - (-1.0 / (rate * 0.050)).exp();
        self.smooth_size += (size.clamp(0.0, 1.0) - self.smooth_size) * sr_tau;
        self.smooth_damp += (damp.clamp(0.0, 1.0) - self.smooth_damp) * sr_tau;
        self.rt60 = match rt60_override {
            // Synced: ramp RT60 toward the note length (smooth division/tempo changes).
            Some(t) if t.is_finite() => self.rt60 + (t.clamp(0.05, TAIL_CAP_S) - self.rt60) * sr_tau,
            // Free mode keeps the original law untouched (bit-exact legacy path).
            _ => 0.25 * 40f32.powf(self.smooth_size),
        };
        let fc = (18000.0 * (1000.0f32 / 18000.0).powf(self.smooth_damp)).min(0.45 * rate);
        let alpha = 1.0 - (-2.0 * std::f32::consts::PI * fc / rate).exp();
        let inp_l = if in_l.is_finite() { in_l } else { 0.0 } * self.enable;
        let inp_r = if in_r.is_finite() { in_r } else { 0.0 } * self.enable;
        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        for i in 0..4 {
            let dl = self.comb_len_l[i] as f32;
            let fb = (10f32.powf(-3.0 * (dl / rate) / self.rt60)).min(0.999);
            let idx = self.comb_idx[i];
            let d = self.comb_l[i][idx];
            self.lp_l[i] += alpha * (d - self.lp_l[i]);
            if self.lp_l[i].abs() < 1.0e-20 { self.lp_l[i] = 0.0; }
            self.comb_l[i][idx] = inp_l + fb * self.lp_l[i];
            self.comb_idx[i] = (idx + 1) % self.comb_len_l[i];
            sum_l += d;
            let dr = self.comb_len_r[i] as f32;
            let fbr = (10f32.powf(-3.0 * (dr / rate) / self.rt60)).min(0.999);
            let idxr = self.comb_idx_r[i];
            let drr = self.comb_r[i][idxr];
            self.lp_r[i] += alpha * (drr - self.lp_r[i]);
            if self.lp_r[i].abs() < 1.0e-20 { self.lp_r[i] = 0.0; }
            self.comb_r[i][idxr] = inp_r + fbr * self.lp_r[i];
            self.comb_idx_r[i] = (idxr + 1) % self.comb_len_r[i];
            sum_r += drr;
        }
        let mut wet_l = sum_l * 0.25 * WET_GAIN;
        let mut wet_r = sum_r * 0.25 * WET_GAIN;
        for i in 0..2 {
            let idx = self.ap_idx[i];
            let d = self.ap_l[i][idx];
            let y = d - ALLPASS_G * wet_l;
            self.ap_l[i][idx] = wet_l + ALLPASS_G * y;
            self.ap_idx[i] = (idx + 1) % self.ap_len_l[i];
            wet_l = y;
            let idxr = self.ap_idx_r[i];
            let dr = self.ap_r[i][idxr];
            let yr = dr - ALLPASS_G * wet_r;
            self.ap_r[i][idxr] = wet_r + ALLPASS_G * yr;
            self.ap_idx_r[i] = (idxr + 1) % self.ap_len_r[i];
            wet_r = yr;
        }
        if !wet_l.is_finite() { wet_l = 0.0; }
        if !wet_r.is_finite() { wet_r = 0.0; }
        let peak = wet_l.abs().max(wet_r.abs());
        self.energy = self.energy.max(peak);
        if peak < self.energy { self.energy *= 0.9999; }
        if self.energy < TAIL_THRESHOLD { self.energy = 0.0; }
        let dry_gain = 1.0 - mix * self.enable;
        let wet_gain = mix;
        (in_l * dry_gain + wet_l * wet_gain, in_r * dry_gain + wet_r * wet_gain)
    }
}

#[cfg(test)]
mod reverb_tests {
    use super::*;

    fn wet_energy(r: &mut Reverb, n: usize, size: f32, damp: f32) -> f32 {
        let mut e = 0.0f32;
        for i in 0..n {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (l, rr) = r.process(inp, inp, size, damp, 1.0, true, 48000.0);
            e += l * l + rr * rr;
        }
        e
    }

    #[test]
    fn impulse_decays_and_size_influences_rt60() {
        let mut small = Reverb::new(48000.0);
        let mut big = Reverb::new(48000.0);
        // energy in a late window: bigger size -> more remaining energy
        let mut es = 0.0; let mut eb = 0.0;
        for i in 0..48000 {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (sl, sr) = small.process(inp, inp, 0.1, 0.5, 1.0, true, 48000.0);
            let (bl, br) = big.process(inp, inp, 0.9, 0.5, 1.0, true, 48000.0);
            if i > 24000 { es += sl*sl+sr*sr; eb += bl*bl+br*br; }
        }
        assert!(eb > es * 2.0, "size must lengthen tail: small={} big={}", es, eb);
        assert!(es > 0.0 && eb > 0.0);
    }

    #[test]
    fn damping_reduces_high_frequency_energy() {
        // Late-window HF/LF energy ratio via one-pole split; high damp -> lower ratio.
        let mut low = Reverb::new(48000.0);
        let mut high = Reverb::new(48000.0);
        let mut lpl = 0.0f32; let mut lph = 0.0f32;
        let mut hfl = 0.0f32; let mut lfl = 0.0f32;
        let mut hfh = 0.0f32; let mut lfh = 0.0f32;
        let a = 0.05f32;
        for i in 0..48000 {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = low.process(inp, inp, 0.5, 0.0, 1.0, true, 48000.0);
            let (h, _) = high.process(inp, inp, 0.5, 1.0, 1.0, true, 48000.0);
            if i > 24000 {
                lpl += a * (l - lpl); let hl = l - lpl;
                lph += a * (h - lph); let hh = h - lph;
                hfl += hl * hl; lfl += lpl * lpl;
                hfh += hh * hh; lfh += lph * lph;
            }
        }
        let rl = hfl / lfl.max(1e-12);
        let rh = hfh / lfh.max(1e-12);
        assert!(rh < rl, "damping must reduce HF/LF ratio: low={} high={}", rl, rh);
    }

    #[test]
    fn stereo_independence() {
        let mut r = Reverb::new(48000.0);
        let mut diff = 0.0;
        for i in 0..20000 {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (l, rr) = r.process(inp, inp, 0.5, 0.5, 1.0, true, 48000.0);
            diff += (l - rr).abs();
        }
        assert!(diff > 0.01, "L/R reverb must differ");
    }

    #[test]
    fn mix_zero_is_dry_and_stable_at_extremes() {
        let mut r = Reverb::new(48000.0);
        for i in 0..2000 {
            let x = (i as f32 * 0.02).sin();
            let (l, rr) = r.process(x, x, 0.5, 0.5, 0.0, true, 48000.0);
            assert!((l - x).abs() < 1e-6 && (rr - x).abs() < 1e-6);
        }
        for size in [0.0f32, 1.0] { for damp in [0.0f32, 1.0] {
            let mut e = Reverb::new(96000.0);
            for i in 0..5000 {
                let inp = if i == 0 { 1.0 } else { 0.0 };
                let (l, rr) = e.process(inp, inp, size, damp, 1.0, true, 96000.0);
                assert!(l.is_finite() && rr.is_finite());
            }
        }}
    }

    #[test]
    fn tail_continues_after_bypass() {
        let mut r = Reverb::new(48000.0);
        for i in 0..2000 {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            r.process(inp, inp, 0.7, 0.3, 1.0, true, 48000.0);
        }
        assert!(r.tail_samples() > 0);
        // disable: no new input, but wet tail must persist for a while
        let mut tail_energy = 0.0;
        for _ in 0..4000 {
            let (l, rr) = r.process(0.0, 0.0, 0.7, 0.3, 1.0, false, 48000.0);
            tail_energy += l * l + rr * rr;
        }
        assert!(tail_energy > 1e-9, "tail must continue after bypass: {}", tail_energy);
        assert!(r.tail_samples() > 0);
    }

    #[test]
    fn synced_rt60_override_controls_decay_independent_of_size() {
        // Same tiny SIZE for both, but a short vs long explicit RT60 target.
        let mut short = Reverb::new(48000.0);
        let mut long = Reverb::new(48000.0);
        let mut es = 0.0f32;
        let mut el = 0.0f32;
        for i in 0..(48000 * 2) {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (sl, sr) = short.process_synced(inp, inp, 0.05, 0.3, 1.0, true, 48000.0, Some(0.25));
            let (ll, lr) = long.process_synced(inp, inp, 0.05, 0.3, 1.0, true, 48000.0, Some(2.0));
            if i > 24000 {
                es += sl * sl + sr * sr;
                el += ll * ll + lr * lr;
            }
        }
        assert!(es > 0.0 && el > 0.0, "both reverbs must produce a tail");
        assert!(el > es * 5.0, "synced RT60 override must control decay: short={} long={}", es, el);
    }

    #[test]
    fn rates_441_48_96_produce_finite_decay() {
        for rate in [44100.0f32, 48000.0, 96000.0] {
            let mut r = Reverb::new(rate);
            let e = wet_energy(&mut r, (rate * 0.5) as usize, 0.5, 0.5);
            assert!(e.is_finite() && e > 0.0, "rate {}", rate);
        }
    }
}
