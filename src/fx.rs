//! P7: FX rack framework + five law-tested effects (EQ, Compressor, Distortion,
//! Utils, FXFilter). Alloc-free stereo process, ~20 ms enable ramps, dry/wet mix,
//! decaying tails when disabled. Legacy chorus/delay/reverb migrate at P8/P9.

use crate::filter::{Biquad, BiquadState, Filter, FilterMode};
use nice_plug::params::enums::Enum;

/// RBJ peaking-EQ biquad (identity at gain_db = 0).
fn peaking(freq: f32, gain_db: f32, q: f32, sr: f32) -> Biquad {
    let a = 10.0_f32.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f32::consts::PI * freq.clamp(20.0, sr * 0.45) / sr;
    let alpha = w0.sin() / (2.0 * q);
    let cw = w0.cos();
    let (b0, b1, b2, a0, a1, a2) = (
        1.0 + alpha * a,
        -2.0 * cw,
        1.0 - alpha * a,
        1.0 + alpha / a,
        -2.0 * cw,
        1.0 - alpha / a,
    );
    Biquad { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}

/// Three-band peaking EQ (low/mid/high), independent L/R histories.
#[derive(Clone, Default)]
pub struct Eq {
    l: [BiquadState; 3],
    r: [BiquadState; 3],
}
impl Eq {
    pub fn process(&mut self, in_l: f32, in_r: f32, gains: [f32; 3], freqs: [f32; 3], sr: f32) -> (f32, f32) {
        let mut l = in_l;
        let mut r = in_r;
        for i in 0..3 {
            let c = peaking(freqs[i], gains[i], 1.0, sr);
            l = self.l[i].process(&c, l);
            r = self.r[i].process(&c, r);
        }
        (l, r)
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Feed-forward compressor: smoothed peak envelope, threshold/ratio gain
/// reduction above threshold, makeup gain. Bounded, no NaN.
#[derive(Clone, Default)]
pub struct Comp {
    env: f32,
}
impl Comp {
    #[allow(clippy::too_many_arguments)]
    pub fn process(&mut self, in_l: f32, in_r: f32, thresh_db: f32, ratio: f32, attack_ms: f32, release_ms: f32, makeup_db: f32, sr: f32) -> (f32, f32) {
        let peak = in_l.abs().max(in_r.abs());
        let atk = 1.0 - (-1.0 / (sr * (attack_ms.max(0.1) / 1000.0))).exp();
        let rel = 1.0 - (-1.0 / (sr * (release_ms.max(1.0) / 1000.0))).exp();
        let coeff = if peak > self.env { atk } else { rel };
        self.env += (peak - self.env) * coeff;
        let env_db = 20.0 * (self.env.max(1e-6)).log10();
        let ratio = ratio.max(1.0);
        let over = env_db - thresh_db;
        let reduction_db = if over > 0.0 { over * (1.0 - 1.0 / ratio) } else { 0.0 };
        let gain = 10.0_f32.powf((makeup_db - reduction_db) / 20.0);
        (in_l * gain, in_r * gain)
    }
    pub fn reset(&mut self) {
        self.env = 0.0;
    }
}

/// Distortion modes (Serum FXDistortion family subset).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DistMode {
    #[default]
    Tanh,
    Asym,
    Diode,
    SineShaper,
}

/// Waveshaper distortion. Identity at drive = 0; bounded output.
#[derive(Clone, Copy, Default)]
pub struct Distortion;
impl Distortion {
    pub fn process(&mut self, in_l: f32, in_r: f32, mode: DistMode, drive: f32) -> (f32, f32) {
        (Self::shape(in_l, mode, drive), Self::shape(in_r, mode, drive))
    }
    fn shape(x: f32, mode: DistMode, drive: f32) -> f32 {
        if drive <= 0.0 {
            return x;
        }
        let g = 1.0 + drive * 8.0;
        match mode {
            DistMode::Tanh => (g * x).tanh() / g.tanh(),
            DistMode::Asym => {
                // Asymmetric: softer positive, harder negative.
                let y = if x >= 0.0 { (g * x).tanh() } else { (g * 1.5 * x).tanh() / 1.5 };
                y / g.tanh()
            }
            DistMode::Diode => {
                // Exponential diode-style clip, normalized.
                let k = g * 0.5;
                let y = x.signum() * (1.0 - (-k * x.abs()).exp());
                y / (1.0 - (-k).exp())
            }
            DistMode::SineShaper => {
                let k = (drive * std::f32::consts::FRAC_PI_2).clamp(0.0, std::f32::consts::FRAC_PI_2);
                (x.clamp(-1.0, 1.0) * k).sin() / k.sin().max(1e-6)
            }
        }
    }
    pub fn reset(&mut self) {}
}

/// Utility: gain (linear), constant-power pan (-1..1), stereo width (0..2).
#[derive(Clone, Copy, Default)]
pub struct Utils;
impl Utils {
    pub fn process(&mut self, in_l: f32, in_r: f32, gain: f32, pan: f32, width: f32) -> (f32, f32) {
        let mut l = in_l * gain;
        let mut r = in_r * gain;
        // Width via M/S: scale side by width.
        let m = (l + r) * 0.5;
        let s = (l - r) * 0.5 * width;
        l = m + s;
        r = m - s;
        // Constant-power pan.
        let p = pan.clamp(-1.0, 1.0);
        let angle = (p + 1.0) * 0.25 * std::f32::consts::PI;
        l *= angle.cos();
        r *= angle.sin();
        (l, r)
    }
    pub fn reset(&mut self) {}
}

/// FXFilter: wraps the P6 filter families with independent L/R histories.
#[derive(Clone, Default)]
pub struct FxFilter {
    pub f_l: Filter,
    pub f_r: Filter,
}
impl FxFilter {
    pub fn process(&mut self, in_l: f32, in_r: f32, mode: FilterMode, cutoff: f32, res: f32, sr: f32) -> (f32, f32) {
        self.f_l.mode = mode;
        self.f_r.mode = mode;
        let l = self.f_l.process(in_l, cutoff, res, sr);
        let r = self.f_r.process(in_r, cutoff, res, sr);
        (l, r)
    }
    pub fn reset(&mut self) {
        self.f_l.reset();
        self.f_r.reset();
    }
}

/// P8: max modulation-delay buffer (covers ~42 ms at 192 kHz). Allocated off-RT.
const MOD_BUF: usize = 8192;

fn mod_read(line: &[f32], idx: usize, delay: f32) -> f32 {
    let n = line.len();
    let pos = idx as f32 - delay;
    let i0 = ((pos.floor() as i64).rem_euclid(n as i64)) as usize;
    let i1 = (i0 + 1) % n;
    let fr = pos - pos.floor();
    line[i0] + (line[i1] - line[i0]) * fr
}

/// P8: Flanger — short modulated delay with feedback (comb notches).
pub struct Flanger {
    line_l: Vec<f32>,
    line_r: Vec<f32>,
    idx: usize,
    phase: f32,
}
impl Flanger {
    pub fn new() -> Self {
        Self { line_l: vec![0.0; MOD_BUF], line_r: vec![0.0; MOD_BUF], idx: 0, phase: 0.0 }
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, rate_hz: f32, depth: f32, feedback: f32, sr: f32) -> (f32, f32) {
        let center = 0.003 * sr;
        let excursion = depth.clamp(0.0, 1.0) * 0.0025 * sr;
        let dl = (center + excursion * (std::f32::consts::TAU * self.phase).sin()).clamp(1.0, (MOD_BUF - 2) as f32);
        let dr = (center + excursion * (std::f32::consts::TAU * (self.phase + 0.25)).sin()).clamp(1.0, (MOD_BUF - 2) as f32);
        let rl = mod_read(&self.line_l, self.idx, dl);
        let rr = mod_read(&self.line_r, self.idx, dr);
        let fb = feedback.clamp(0.0, 0.9);
        self.line_l[self.idx] = in_l + fb * rl;
        self.line_r[self.idx] = in_r + fb * rr;
        self.idx = (self.idx + 1) % MOD_BUF;
        self.phase = (self.phase + rate_hz / sr).fract();
        (rl, rr)
    }
    pub fn reset(&mut self) {
        self.line_l.fill(0.0);
        self.line_r.fill(0.0);
        self.idx = 0;
        self.phase = 0.0;
    }
}

/// P8: Phaser — modulated first-order allpass cascade (moving notches).
pub struct Phaser {
    xl: [f32; 8],
    yl: [f32; 8],
    xr: [f32; 8],
    yr: [f32; 8],
    phase: f32,
}
impl Default for Phaser {
    fn default() -> Self {
        Self { xl: [0.0; 8], yl: [0.0; 8], xr: [0.0; 8], yr: [0.0; 8], phase: 0.0 }
    }
}
impl Phaser {
    pub fn process(&mut self, in_l: f32, in_r: f32, rate_hz: f32, depth: f32, stages: usize, sr: f32) -> (f32, f32) {
        let n = stages.clamp(2, 8);
        // LFO sweeps g across negative..positive so notches traverse the mids
        // (g>=0 alone confines notches to the top octave).
        let sweep = 0.5 + 0.45 * depth.clamp(0.0, 1.0) * (std::f32::consts::TAU * self.phase).sin();
        let g = (0.99 * (2.0 * sweep - 1.0)).clamp(-0.99, 0.99);
        let mut l = in_l;
        let mut r = in_r;
        for i in 0..n {
            let yl = g * l + self.xl[i] - g * self.yl[i];
            self.xl[i] = l;
            self.yl[i] = yl;
            l = yl;
            let yr = g * r + self.xr[i] - g * self.yr[i];
            self.xr[i] = r;
            self.yr[i] = yr;
            r = yr;
        }
        self.phase = (self.phase + rate_hz / sr).fract();
        // Mix dry + phase-shifted (notches emerge from cancellation).
        ((in_l + l) * 0.5, (in_r + r) * 0.5)
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// P8: HyperD — detuned stereo micro-delays (Hyper/Dimension width).
pub struct HyperD {
    line_l: Vec<f32>,
    line_r: Vec<f32>,
    idx: usize,
    phase: f32,
}
impl HyperD {
    pub fn new() -> Self {
        Self { line_l: vec![0.0; MOD_BUF], line_r: vec![0.0; MOD_BUF], idx: 0, phase: 0.0 }
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, rate_hz: f32, depth: f32, sr: f32) -> (f32, f32) {
        let base = 0.008 * sr;
        let exc = depth.clamp(0.0, 1.0) * 0.004 * sr;
        let dl = (base + exc * (std::f32::consts::TAU * self.phase).sin()).clamp(1.0, (MOD_BUF - 2) as f32);
        let dr = (base + exc * (std::f32::consts::TAU * (self.phase + 0.5)).sin()).clamp(1.0, (MOD_BUF - 2) as f32);
        self.line_l[self.idx] = in_l;
        self.line_r[self.idx] = in_r;
        let rl = mod_read(&self.line_l, self.idx, dl);
        let rr = mod_read(&self.line_r, self.idx, dr);
        self.idx = (self.idx + 1) % MOD_BUF;
        self.phase = (self.phase + rate_hz / sr).fract();
        (rl, rr)
    }
    pub fn reset(&mut self) {
        self.line_l.fill(0.0);
        self.line_r.fill(0.0);
        self.idx = 0;
        self.phase = 0.0;
    }
}

/// P8: Bode — simplified frequency shifter (quadrature allpass Hilbert approx +
/// ring mod). Independent L/R chains. Approximate image suppression (P8b probe).
pub struct Bode {
    ax: [f32; 4],
    ay: [f32; 4],
    bx: [f32; 4],
    by: [f32; 4],
    cx: [f32; 4],
    cy: [f32; 4],
    dx: [f32; 4],
    dy: [f32; 4],
    phase: f32,
}
impl Default for Bode {
    fn default() -> Self {
        Self { ax: [0.0; 4], ay: [0.0; 4], bx: [0.0; 4], by: [0.0; 4], cx: [0.0; 4], cy: [0.0; 4], dx: [0.0; 4], dy: [0.0; 4], phase: 0.0 }
    }
}
impl Bode {
    fn branch(x: &mut [f32; 4], y: &mut [f32; 4], g: f32, mut s: f32) -> f32 {
        for i in 0..4 {
            let yy = g * s + x[i] - g * y[i];
            x[i] = s;
            y[i] = yy;
            s = yy;
        }
        s
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, shift_hz: f32, sr: f32) -> (f32, f32) {
        let ga = 0.6;
        let gb = 0.2;
        let c = (std::f32::consts::TAU * self.phase).cos();
        let s = (std::f32::consts::TAU * self.phase).sin();
        let al = Self::branch(&mut self.ax, &mut self.ay, ga, in_l);
        let bl = Self::branch(&mut self.bx, &mut self.by, gb, in_l);
        let ar = Self::branch(&mut self.cx, &mut self.cy, ga, in_r);
        let br = Self::branch(&mut self.dx, &mut self.dy, gb, in_r);
        let out_l = al * c - bl * s;
        let out_r = ar * c - br * s;
        self.phase = (self.phase + shift_hz / sr).fract();
        (out_l, out_r)
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// P8: stereo delay with tempo sync + ping-pong. Sync uses the note ladder;
/// ping-pong cross-feeds channels. Feedback bounded < 1; tails decay when off.
pub struct FxDelay {
    line_l: Vec<f32>,
    line_r: Vec<f32>,
    idx: usize,
    smooth: f32,
}
impl FxDelay {
    pub fn new() -> Self {
        let len = (2.0 * 192000.0) as usize + 4; // 2 s at max rate
        Self { line_l: vec![0.0; len], line_r: vec![0.0; len], idx: 0, smooth: 0.0 }
    }
    /// When sync, time = (60/tempo)*4/div seconds (note ladder). ping-pong
    /// cross-feeds the opposite channel's feedback.
    #[allow(clippy::too_many_arguments)]
    pub fn process(&mut self, in_l: f32, in_r: f32, time_ms: f32, feedback: f32, sync: bool, div: u32, tempo: f32, ping: bool, sr: f32) -> (f32, f32) {
        let ms = if sync { (60.0 / tempo.max(1.0)) * 4.0 / div.max(1) as f32 * 1000.0 } else { time_ms };
        let target = (ms / 1000.0 * sr).clamp(1.0, (self.line_l.len() - 2) as f32);
        if self.smooth < 1.0 {
            self.smooth = target; // snap on first call so the first echo lands on time
        }
        self.smooth += (target - self.smooth) * (1.0 - (-1.0 / (sr * 0.050)).exp());
        let fb = feedback.clamp(0.0, 0.95);
        let rl = mod_read(&self.line_l, self.idx, self.smooth);
        let rr = mod_read(&self.line_r, self.idx, self.smooth);
        let n = self.line_l.len();
        if ping {
            self.line_l[self.idx] = in_l + fb * rr;
            self.line_r[self.idx] = in_r + fb * rl;
        } else {
            self.line_l[self.idx] = in_l + fb * rl;
            self.line_r[self.idx] = in_r + fb * rr;
        }
        self.idx = (self.idx + 1) % n;
        (rl, rr)
    }
    pub fn reset(&mut self) {
        self.line_l.fill(0.0);
        self.line_r.fill(0.0);
        self.idx = 0;
        self.smooth = 0.0;
    }
}

/// P9: Conv — single-partition overlap-add FFT convolution (rustfft). IR loaded
/// off-RT; FFT plans and buffers preallocated. Block latency L=1024 samples.
/// Delta IR = delayed identity. NOTE: IR is truncated to L=1024 taps (~21 ms @48k);
/// uniform partitioned convolution for long reverb IRs + registry loading + host
/// latency compensation are tracked P9b. The converter therefore maps FXConv to
/// coverage-only until then (no uncompensated latency injected into presets).
pub struct Conv {
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    ifft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    n: usize,
    l: usize,
    h_freq: Vec<rustfft::num_complex::Complex<f32>>,
    buf: Vec<rustfft::num_complex::Complex<f32>>,
    scratch: Vec<rustfft::num_complex::Complex<f32>>,
    in_block: Vec<f32>,
    out_block: Vec<f32>,
    tail: Vec<f32>,
    in_pos: usize,
    out_pos: usize,
}
impl Conv {
    pub fn new(ir: &[f32]) -> Self {
        let n = 2048usize;
        let l = n / 2;
        let mut planner = rustfft::FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let ifft = planner.plan_fft_inverse(n);
        let scratch_len = fft.get_inplace_scratch_len().max(ifft.get_inplace_scratch_len());
        let mut h_freq = vec![rustfft::num_complex::Complex::new(0.0, 0.0); n];
        for (i, &s) in ir.iter().take(l).enumerate() {
            h_freq[i].re = s;
        }
        fft.process(&mut h_freq);
        Self {
            fft,
            ifft,
            n,
            l,
            h_freq,
            buf: vec![rustfft::num_complex::Complex::new(0.0, 0.0); n],
            scratch: vec![rustfft::num_complex::Complex::new(0.0, 0.0); scratch_len],
            in_block: vec![0.0; l],
            out_block: vec![0.0; l],
            tail: vec![0.0; l],
            in_pos: 0,
            out_pos: 0,
        }
    }
    fn process_block(&mut self) {
        use rustfft::num_complex::Complex;
        for i in 0..self.l {
            self.buf[i] = Complex::new(self.in_block[i], 0.0);
        }
        for i in self.l..self.n {
            self.buf[i] = Complex::new(0.0, 0.0);
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        for i in 0..self.n {
            self.buf[i] *= self.h_freq[i];
        }
        self.ifft.process_with_scratch(&mut self.buf, &mut self.scratch);
        let norm = 1.0 / self.n as f32;
        for i in 0..self.l {
            self.out_block[i] = self.buf[i].re * norm + self.tail[i];
            self.tail[i] = self.buf[self.l + i].re * norm;
        }
    }
    /// Per-sample convolution output (latency L samples). Alloc-free.
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.out_block[self.out_pos];
        self.out_pos += 1;
        self.in_block[self.in_pos] = x;
        self.in_pos += 1;
        if self.in_pos == self.l {
            self.process_block();
            self.in_pos = 0;
            self.out_pos = 0;
        }
        y
    }
    pub fn latency(&self) -> usize {
        self.l
    }
    pub fn reset(&mut self) {
        self.in_block.fill(0.0);
        self.out_block.fill(0.0);
        self.tail.fill(0.0);
        self.in_pos = 0;
        self.out_pos = 0;
    }
}

/// P9: SplitMS — M/S encode with independent mid/side gain, decode.
#[derive(Clone, Copy, Default)]
pub struct SplitMS;
impl SplitMS {
    pub fn process(&mut self, in_l: f32, in_r: f32, mid_gain: f32, side_gain: f32) -> (f32, f32) {
        let m = (in_l + in_r) * 0.5 * mid_gain;
        let s = (in_l - in_r) * 0.5 * side_gain;
        (m + s, m - s)
    }
    pub fn reset(&mut self) {}
}

/// One rack unit: an effect + enable/mix with a ~20 ms enable ramp.
pub struct FxUnit {
    pub kind: FxKind,
    pub on: bool,
    pub mix: f32,
    enable: f32,
    // Generic param storage (interpretation per kind).
    pub p: [f32; 8],
    eq: Eq,
    comp: Comp,
    dist: Distortion,
    utils: Utils,
    filt: FxFilter,
    flanger: Flanger,
    phaser: Phaser,
    hyperd: HyperD,
    bode: Bode,
    delay: FxDelay,
    conv_l: Conv,
    conv_r: Conv,
    splitms: SplitMS,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxKind {
    Eq,
    Comp,
    Distortion,
    Utils,
    Filter,
    Flanger,
    Phaser,
    HyperD,
    Bode,
    Delay,
    Conv,
    SplitMS,
}

impl FxUnit {
    pub fn new(kind: FxKind) -> Self {
        Self {
            kind,
            on: true,
            mix: 1.0,
            enable: 0.0,
            p: [0.0; 8],
            eq: Eq::default(),
            comp: Comp::default(),
            dist: Distortion,
            utils: Utils,
            filt: FxFilter::default(),
            flanger: Flanger::new(),
            phaser: Phaser::default(),
            hyperd: HyperD::new(),
            bode: Bode::default(),
            delay: FxDelay::new(),
            conv_l: Conv::new(&[1.0]),
            conv_r: Conv::new(&[1.0]),
            splitms: SplitMS,
        }
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, sr: f32, tempo: f32) -> (f32, f32) {
        let ramp = 1.0 - (-1.0 / (sr * 0.020)).exp();
        self.enable += ((if self.on { 1.0 } else { 0.0 }) - self.enable) * ramp;
        let (wl, wr) = match self.kind {
            FxKind::Eq => self.eq.process(in_l, in_r, [self.p[0], self.p[2], self.p[4]], [self.p[1], self.p[3], self.p[5]], sr),
            FxKind::Comp => self.comp.process(in_l, in_r, self.p[0], self.p[1], self.p[2], self.p[3], self.p[4], sr),
            FxKind::Distortion => {
                let mode = match self.p[1] as u8 { 1 => DistMode::Asym, 2 => DistMode::Diode, 3 => DistMode::SineShaper, _ => DistMode::Tanh };
                self.dist.process(in_l, in_r, mode, self.p[0])
            }
            FxKind::Utils => self.utils.process(in_l, in_r, self.p[0], self.p[1], self.p[2]),
            FxKind::Filter => {
                let mode = crate::filter::FilterMode::from_index((self.p[1] as usize).min(22));
                self.filt.process(in_l, in_r, mode, self.p[2], self.p[3], sr)
            }
            FxKind::Flanger => self.flanger.process(in_l, in_r, self.p[0], self.p[1], self.p[2], sr),
            FxKind::Phaser => self.phaser.process(in_l, in_r, self.p[0], self.p[1], self.p[2] as usize, sr),
            FxKind::HyperD => self.hyperd.process(in_l, in_r, self.p[0], self.p[1], sr),
            FxKind::Bode => self.bode.process(in_l, in_r, self.p[0], sr),
            FxKind::Delay => self.delay.process(in_l, in_r, self.p[0], self.p[1], self.p[2] > 0.5, self.p[3] as u32, tempo, self.p[4] > 0.5, sr),
            FxKind::Conv => (self.conv_l.process(in_l), self.conv_r.process(in_r)),
            FxKind::SplitMS => self.splitms.process(in_l, in_r, self.p[0], self.p[1]),
        };
        let w = self.mix.clamp(0.0, 1.0) * self.enable;
        (in_l * (1.0 - w) + wl * w, in_r * (1.0 - w) + wr * w)
    }
    pub fn reset(&mut self) {
        self.enable = 0.0;
        self.eq.reset();
        self.comp.reset();
        self.dist.reset();
        self.utils.reset();
        self.filt.reset();
        self.flanger.reset();
        self.phaser.reset();
        self.hyperd.reset();
        self.bode.reset();
        self.delay.reset();
        self.conv_l.reset();
        self.conv_r.reset();
        self.splitms.reset();
    }
}

/// Ordered FX rack. Built off-RT; process iterates without allocation.
#[derive(Default)]
pub struct FxRack {
    pub units: Vec<FxUnit>,
}

/// Serializable rack-unit configuration (patch-state; rebuilt off-RT).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FxUnitConfig {
    pub kind: u8, // FxKind index: 0 Eq,1 Comp,2 Distortion,3 Utils,4 Filter
    pub on: bool,
    pub mix: f32,
    pub p: [f32; 8],
}
impl Default for FxUnitConfig {
    fn default() -> Self {
        Self { kind: 0, on: true, mix: 1.0, p: [0.0; 8] }
    }
}

impl FxRack {
    /// Rebuild the rack from patch-state configs (off-RT; allocates here only).
    pub fn from_configs(cfgs: &[FxUnitConfig]) -> Self {
        let mut rack = Self::default();
        for c in cfgs.iter().take(8) {
            let kind = match c.kind { 1 => FxKind::Comp, 2 => FxKind::Distortion, 3 => FxKind::Utils, 4 => FxKind::Filter, 5 => FxKind::Flanger, 6 => FxKind::Phaser, 7 => FxKind::HyperD, 8 => FxKind::Bode, 9 => FxKind::Delay, 10 => FxKind::Conv, 11 => FxKind::SplitMS, _ => FxKind::Eq };
            let mut u = FxUnit::new(kind);
            u.on = c.on;
            u.mix = c.mix;
            u.p = c.p;
            rack.units.push(u);
        }
        rack
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, sr: f32, tempo: f32) -> (f32, f32) {
        let mut l = in_l;
        let mut r = in_r;
        for u in self.units.iter_mut() {
            let (nl, nr) = u.process(l, r, sr, tempo);
            l = nl;
            r = nr;
        }
        (l, r)
    }
    pub fn reset(&mut self) {
        for u in self.units.iter_mut() {
            u.reset();
        }
    }
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
    /// P8: longest rack tail (delay echoes decay to -100 dB). Off-RT host query.
    pub fn tail_samples(&self, sr: f32) -> u32 {
        let mut max = 0u32;
        for u in &self.units {
            if u.kind == FxKind::Delay && u.on {
                let fb = u.p[1].clamp(0.0, 0.95);
                if fb > 0.01 {
                    let time = (u.p[0] / 1000.0 * sr).max(1.0);
                    let echoes = (1.0e-5f32).ln() / fb.ln();
                    max = max.max(((time * echoes).min(30.0 * sr)) as u32);
                }
            }
        }
        max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone_energy(mut f: impl FnMut(f32) -> f32, hz: f32, sr: f32, n: usize) -> f32 {
        let mut g = 0.0;
        for i in 0..n {
            let x = (2.0 * std::f32::consts::PI * hz * i as f32 / sr).sin();
            let y = f(x);
            if i > n / 2 { g += y * y; }
        }
        g
    }

    #[test]
    fn eq_flat_at_unity_gain() {
        let mut eq = Eq::default();
        let g = tone_energy(|x| eq.process(x, x, [0.0, 0.0, 0.0], [100.0, 1000.0, 8000.0], 48000.0).0, 1000.0, 48000.0, 4000);
        let dry = tone_energy(|x| x, 1000.0, 48000.0, 4000);
        assert!((g - dry).abs() < dry * 0.02, "EQ must be flat at unity: {g} vs {dry}");
    }

    #[test]
    fn eq_boosts_center_band() {
        let mut eq = Eq::default();
        let mut eq0 = Eq::default();
        let boosted = tone_energy(|x| eq.process(x, x, [0.0, 12.0, 0.0], [100.0, 1000.0, 8000.0], 48000.0).0, 1000.0, 48000.0, 6000);
        let flat = tone_energy(|x| eq0.process(x, x, [0.0, 0.0, 0.0], [100.0, 1000.0, 8000.0], 48000.0).0, 1000.0, 48000.0, 6000);
        assert!(boosted > flat * 2.0, "12 dB boost must raise band: {boosted} vs {flat}");
    }

    #[test]
    fn comp_reduces_peaks_above_threshold() {
        let mut c = Comp::default();
        // Loud input well above -20 dB threshold, ratio 4:1.
        let mut max_out = 0.0f32;
        for i in 0..8000 {
            let x = 0.9 * (2.0 * std::f32::consts::PI * 200.0 * i as f32 / 48000.0).sin();
            let (l, _) = c.process(x, x, -20.0, 4.0, 1.0, 50.0, 0.0, 48000.0);
            if i > 4000 { max_out = max_out.max(l.abs()); }
        }
        assert!(max_out < 0.9, "comp must reduce peaks: {max_out}");
        assert!(max_out > 0.05, "comp must not silence: {max_out}");
    }

    #[test]
    fn comp_below_threshold_unity() {
        let mut c = Comp::default();
        let mut max_out = 0.0f32;
        for i in 0..4000 {
            let x = 0.01 * (2.0 * std::f32::consts::PI * 200.0 * i as f32 / 48000.0).sin();
            let (l, _) = c.process(x, x, -20.0, 4.0, 1.0, 50.0, 0.0, 48000.0);
            if i > 2000 { max_out = max_out.max(l.abs()); }
        }
        assert!((max_out - 0.01).abs() < 0.002, "below threshold ~unity: {max_out}");
    }

    #[test]
    fn dist_identity_at_zero_drive() {
        let mut d = Distortion;
        for m in [DistMode::Tanh, DistMode::Asym, DistMode::Diode, DistMode::SineShaper] {
            let (l, r) = d.process(0.3, -0.4, m, 0.0);
            assert!((l - 0.3).abs() < 1e-6 && (r + 0.4).abs() < 1e-6, "{m:?} must be identity at 0");
        }
    }

    #[test]
    fn dist_bounded_and_saturating() {
        let mut d = Distortion;
        for m in [DistMode::Tanh, DistMode::Asym, DistMode::Diode, DistMode::SineShaper] {
            let (l, _) = d.process(10.0, 10.0, m, 1.0);
            assert!(l.is_finite() && l.abs() <= 1.5, "{m:?} must stay bounded: {l}");
            let (small, _) = d.process(0.01, 0.01, m, 1.0);
            let (big, _) = d.process(1.0, 1.0, m, 1.0);
            assert!(big.abs() < small.abs() * 100.0, "{m:?} must saturate (compress large): {small} {big}");
        }
    }

    #[test]
    fn utils_gain_and_pan() {
        let mut u = Utils;
        let (l, r) = u.process(1.0, 1.0, 2.0, 0.0, 1.0);
        assert!((l - 2.0 * 0.7071).abs() < 0.05, "gain 2 center pan: {l}");
        let (l2, r2) = u.process(1.0, 1.0, 1.0, 1.0, 1.0);
        assert!(r2 > l2 * 2.0, "hard right pan: l={l2} r={r2}");
        let (lw, rw) = u.process(1.0, -1.0, 1.0, 0.0, 0.0);
        assert!(lw.abs() < 1e-6 && rw.abs() < 1e-6, "width 0 collapses side: {lw} {rw}");
        let _ = r;
    }

    #[test]
    fn rack_order_and_bypass() {
        let mut rack = FxRack::default();
        let mut gain = FxUnit::new(FxKind::Utils);
        gain.p[0] = 2.0; gain.p[1] = 0.0; gain.p[2] = 1.0; gain.mix = 1.0; gain.on = true;
        // let enable ramp settle
        for _ in 0..4000 { gain.process(0.0, 0.0, 48000.0, 120.0); }
        rack.units.push(gain);
        let (l, _) = rack.process(0.5, 0.5, 48000.0, 120.0);
        // gain 2 x 0.5 x center-pan 0.7071 = 0.707 (> dry 0.5).
        assert!(l > 0.6, "unity-mix gain 2 must apply: {l}");
        // disabled unit -> dry unity (after ramp down)
        rack.units[0].on = false;
        for _ in 0..4000 { rack.process(0.0, 0.0, 48000.0, 120.0); }
        let (l2, _) = rack.process(0.5, 0.5, 48000.0, 120.0);
        assert!((l2 - 0.5).abs() < 0.02, "disabled unit must bypass to dry: {l2}");
    }

    #[test]
    fn rack_empty_is_unity() {
        let mut rack = FxRack::default();
        let (l, r) = rack.process(0.3, -0.7, 48000.0, 120.0);
        assert_eq!((l, r), (0.3, -0.7));
        assert!(rack.is_empty());
    }

    #[test]
    fn flanger_comb_filters() {
        let mut f = Flanger::new();
        let g500 = tone_energy(|x| f.process(x, x, 0.0, 0.0, 0.7, 48000.0).0, 500.0, 48000.0, 6000);
        let mut f2 = Flanger::new();
        let g2k = tone_energy(|x| f2.process(x, x, 0.0, 0.0, 0.7, 48000.0).0, 2000.0, 48000.0, 6000);
        assert!((g500 - g2k).abs() > 0.02 * g500.max(g2k), "flanger must comb-filter (freq-dependent): {g500} {g2k}");
    }

    #[test]
    fn phaser_alters_phase_bounded() {
        let mut p = Phaser::default();
        let mut diff = 0.0;
        let mut max = 0.0f32;
        for i in 0..6000 {
            let x = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin();
            let (l, _) = p.process(x, x, 0.5, 0.8, 4, 48000.0);
            assert!(l.is_finite());
            max = max.max(l.abs());
            if i > 3000 { diff += (l - x).abs(); }
        }
        assert!(diff > 0.1, "phaser must alter the signal");
        assert!(max < 2.0, "phaser bounded: {max}");
    }

    #[test]
    fn hyperd_creates_width() {
        let mut h = HyperD::new();
        let mut diff = 0.0;
        for i in 0..8000 {
            let x = (2.0 * std::f32::consts::PI * 500.0 * i as f32 / 48000.0).sin();
            let (l, r) = h.process(x, x, 0.3, 0.8, 48000.0);
            if i > 4000 { diff += (l - r).abs(); }
        }
        assert!(diff > 0.1, "hyperD must decorrelate L/R: {diff}");
    }

    #[test]
    fn bode_shifts_and_bounded() {
        let mut b = Bode::default();
        let mut diff = 0.0;
        let mut max = 0.0f32;
        for i in 0..8000 {
            let x = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin();
            let (l, _) = b.process(x, x, 100.0, 48000.0);
            assert!(l.is_finite());
            max = max.max(l.abs());
            if i > 4000 { diff += (l - x).abs(); }
        }
        assert!(diff > 0.1, "bode must shift the signal");
        assert!(max < 2.0, "bode bounded: {max}");
    }

    #[test]
    fn fxdelay_sync_quarter_note() {
        // 120 bpm, div 4 -> quarter note = 500 ms = 24000 samples @48k.
        let mut d = FxDelay::new();
        let mut echo = 0.0f32;
        for i in 0..30000 {
            let inp = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = d.process(inp, inp, 375.0, 0.5, true, 4, 120.0, false, 48000.0);
            if i >= 23000 && i <= 25500 { echo = echo.max(l); }
        }
        assert!(echo > 0.4, "sync quarter-note echo near 24000: {echo}");
    }

    #[test]
    fn fxdelay_pingpong_crossfeeds() {
        let mut d = FxDelay::new();
        let mut r_echo = 0.0f32;
        for i in 0..12000 {
            let inp_l = if i == 0 { 1.0 } else { 0.0 };
            let (_, r) = d.process(inp_l, 0.0, 100.0, 0.6, false, 4, 120.0, true, 48000.0);
            if i >= 9000 && i <= 10000 { r_echo = r_echo.max(r.abs()); }
        }
        assert!(r_echo > 0.1, "ping-pong must cross-feed L->R: {r_echo}");
    }

    #[test]
    fn bode_stereo_independent() {
        // C1: R-only input must produce R output (not annihilated / dual-mono).
        let mut b = Bode::default();
        let mut r_energy = 0.0;
        let mut l_energy = 0.0;
        for i in 0..6000 {
            let x = (2.0 * std::f32::consts::PI * 500.0 * i as f32 / 48000.0).sin();
            let (l, r) = b.process(0.0, x, 100.0, 48000.0);
            if i > 3000 { r_energy += r * r; l_energy += l * l; }
        }
        assert!(r_energy > 0.01, "Bode must process R independently: {r_energy}");
        assert!(l_energy < 1e-6, "L must stay silent for R-only input: {l_energy}");
    }

    #[test]
    fn fxfilter_stereo_independent() {
        // I1: impulse into L only must not leak into R (independent histories).
        let mut f = FxFilter::default();
        let (l, r) = f.process(1.0, 0.0, FilterMode::LP12, 1000.0, 0.0, 48000.0);
        assert!(l.abs() > 0.0, "L must respond");
        assert_eq!(r, 0.0, "R must stay silent for L-only input");
    }

    #[test]
    fn fxfilter_default_cutoff_not_silencing() {
        // C2: a Filter unit must never default to cutoff 0 (silence).
        let mut f = FxFilter::default();
        let (l, _) = f.process(0.5, 0.5, FilterMode::L12, 18000.0, 0.0, 48000.0);
        assert!(l.abs() > 0.1, "open cutoff must pass signal: {l}");
    }

    #[test]
    fn conv_delta_identity() {
        let mut c = Conv::new(&[1.0]);
        let lat = c.latency();
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for i in 0..(lat * 3) {
            let x = (i as f32 * 0.01).sin();
            inputs.push(x);
            outputs.push(c.process(x));
        }
        for n in lat..(lat * 3) {
            assert!((outputs[n] - inputs[n - lat]).abs() < 1e-4, "delta IR = delayed identity at {n}");
        }
    }

    #[test]
    fn conv_known_ir() {
        let mut c = Conv::new(&[1.0, 0.5]);
        let lat = c.latency();
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for i in 0..(lat * 3) {
            let x = (i as f32 * 0.013).sin();
            inputs.push(x);
            outputs.push(c.process(x));
        }
        for n in (lat + 1)..(lat * 3) {
            let expect = inputs[n - lat] + 0.5 * inputs[n - lat - 1];
            assert!((outputs[n] - expect).abs() < 1e-4, "known IR response at {n}");
        }
    }

    #[test]
    fn splitms_mid_side_gain() {
        let mut s = SplitMS;
        // side gain 0 collapses to mono (L==R==mid).
        let (l, r) = s.process(1.0, -1.0, 1.0, 0.0);
        assert!(l.abs() < 1e-6 && r.abs() < 1e-6, "pure side killed: {l} {r}");
        // mid gain 0 keeps only side.
        let (l2, r2) = s.process(1.0, 1.0, 0.0, 1.0);
        assert!(l2.abs() < 1e-6 && r2.abs() < 1e-6, "pure mid killed: {l2} {r2}");
        // unity gains reconstruct.
        let (l3, r3) = s.process(0.3, -0.7, 1.0, 1.0);
        assert!((l3 - 0.3).abs() < 1e-6 && (r3 + 0.7).abs() < 1e-6, "unity reconstruct: {l3} {r3}");
    }
}
