//! Global filter stage (after voice summation).
//!
//! Legacy LP6 calls the original one-pole helper unchanged. New modes use RBJ
//! Audio EQ Cookbook biquads with independent L/R histories.

use nice_plug::params::enums::Enum;

/// Filter mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Enum)]
pub enum FilterMode {
    /// Original one-pole (unchanged).
    #[default]
    #[id = "legacy-lp6"]
    LegacyLP6,
    /// One resonant low-pass biquad.
    #[id = "lp12"]
    LP12,
    /// Two identical LP12 sections in series.
    #[id = "lp24"]
    LP24,
    /// One high-pass biquad.
    #[id = "hp12"]
    HP12,
    /// One band-pass biquad, constant 0 dB peak.
    #[id = "bp12"]
    BP12,
    // P6: Serum filter type families (appended; original ids preserved).
    /// MG Low 6/12/18/24 dB (Moog ladder taps).
    #[id = "mg-l6"]
    MgL6,
    #[id = "mg-l12"]
    MgL12,
    #[id = "mg-l18"]
    MgL18,
    #[id = "mg-l24"]
    MgL24,
    /// MG Ladder (smooth 24 dB), Acid / EMS ladder variants.
    #[id = "ladder-mg"]
    LadderMg,
    #[id = "ladder-acid"]
    LadderAcid,
    #[id = "ladder-ems"]
    LadderEMS,
    /// MG Dirty (saturated ladder).
    #[id = "dirty-mg"]
    DirtyMg,
    /// SVF Low 12/18/24 dB.
    #[id = "l12"]
    L12,
    #[id = "l18"]
    L18,
    #[id = "l24"]
    L24,
    /// SVF High 12/18/24 dB.
    #[id = "h12"]
    H12,
    #[id = "h18"]
    H18,
    #[id = "h24"]
    H24,
    /// SVF Band 12/24 dB.
    #[id = "b12"]
    B12,
    #[id = "b24"]
    B24,
    /// Multi HP (dual SVF High+Peak), Multi LH (dual SVF Low+High).
    #[id = "multi-hp12"]
    MultiHP12,
    #[id = "multi-lh12"]
    MultiLH12,
}

/// Biquad coefficients (normalized by a0).
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Biquad {
    /// Compute RBJ biquad coefficients for the given mode at `cutoff` Hz with
    /// `resonance` in [0, 1], at `sample_rate`.
    pub fn new(mode: FilterMode, cutoff: f32, resonance: f32, sample_rate: f32) -> Self {
        let q = 0.70710678 + 2.29289322 * resonance;
        let w0 = 2.0 * std::f32::consts::PI * cutoff / sample_rate;
        let alpha = (w0).sin() / (2.0 * q);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let (b0, b1, b2, a0, a1, a2) = match mode {
            FilterMode::LegacyLP6 => {
                // Not used; legacy path calls the one-pole helper directly.
                (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
            }
            FilterMode::LP12 => {
                let b = (1.0 - cos_w0) / 2.0;
                (b, 1.0 - cos_w0, b, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha)
            }
            FilterMode::HP12 => {
                let b = (1.0 + cos_w0) / 2.0;
                (b, -(1.0 + cos_w0), b, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha)
            }
            FilterMode::BP12 => {
                // Constant 0 dB peak (not peak-Q): numerator = alpha,0,-alpha.
                (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha)
            }
            FilterMode::LP24 => {
                // Identical to LP12; applied twice in series.
                let b = (1.0 - cos_w0) / 2.0;
                (b, 1.0 - cos_w0, b, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha)
            }
            // P6 ladder/SVF/Multi modes are dispatched in Filter::process; only
            // the base biquad modes above reach here. Fallback = LP12.
            _ => {
                let b = (1.0 - cos_w0) / 2.0;
                (b, 1.0 - cos_w0, b, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha)
            }
        };
        Biquad {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

/// Per-channel biquad state.
#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadState {
    pub x1: f32,
    pub x2: f32,
    pub y1: f32,
    pub y2: f32,
}

impl BiquadState {
    pub fn process(&mut self, coeff: &Biquad, input: f32) -> f32 {
        let y = coeff.b0 * input + coeff.b1 * self.x1 + coeff.b2 * self.x2
            - coeff.a1 * self.y1 - coeff.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = input;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// P6: Moog-style 4-pole ladder. Four cascaded one-pole stages with global
/// resonance feedback from the last stage, tanh-limited for stability at full
/// resonance. Taps: s1=6 dB, s2=12, s3=18, s4=24 dB/oct.
#[derive(Debug, Clone, Copy, Default)]
pub struct LadderState {
    s1: f32,
    s2: f32,
    s3: f32,
    s4: f32,
}

impl LadderState {
    /// Process one sample; `poles` selects the tap (1..4). `drive` adds input
    /// saturation (Dirty/Acid variants). Returns the tapped stage.
    pub fn process(&mut self, input: f32, cutoff: f32, res: f32, sr: f32, poles: u8, drive: f32) -> f32 {
        let alpha = (1.0 - (-std::f32::consts::TAU * cutoff / sr).exp()).clamp(0.0, 1.0);
        let k = 4.0 * res.clamp(0.0, 1.0);
        let fb = (k * self.s4).tanh();
        let mut x = input - fb;
        if drive > 0.0 {
            let g = 1.0 + drive * 4.0;
            x = (g * x).tanh() / g.tanh();
        }
        self.s1 += alpha * (x - self.s1);
        self.s2 += alpha * (self.s1 - self.s2);
        self.s3 += alpha * (self.s2 - self.s3);
        self.s4 += alpha * (self.s3 - self.s4);
        match poles {
            1 => self.s1,
            2 => self.s2,
            3 => self.s3,
            _ => self.s4,
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Global filter state (independent L/R histories).
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub mode: FilterMode,
    pub left: BiquadState,
    pub right: BiquadState,
    /// Second LP24 section (independent history, true cascade).
    pub left2: BiquadState,
    pub right2: BiquadState,
    /// Legacy one-pole history (used by Legacy LP6).
    pub legacy: f32,
    /// P6: Moog ladder state (MG family).
    pub ladder: LadderState,
    /// P6: extra one-pole for 18 dB SVF cascade (12 dB biquad + 6 dB one-pole).
    pub extra_lp: f32,
    /// P6: second SVF section for Multi dual modes.
    pub multi: BiquadState,
}

impl Filter {
    /// Process one sample through the filter. `input` is the mono summed signal.
    /// Returns the filtered mono signal (copied to both channels).
    pub fn process(&mut self, input: f32, cutoff: f32, resonance: f32, sample_rate: f32) -> f32 {
        match self.mode {
            FilterMode::LegacyLP6 => {
                let alpha = 1.0 - (-std::f32::consts::TAU * cutoff / sample_rate).exp();
                self.legacy = crate::dsp::lowpass(self.legacy, input, alpha);
                self.legacy
            }
            FilterMode::LP12 | FilterMode::LP24 | FilterMode::HP12 | FilterMode::BP12 => {
                let coeff = Biquad::new(self.mode, cutoff, resonance, sample_rate);
                let mut l = self.left.process(&coeff, input);
                if self.mode == FilterMode::LP24 {
                    // True cascade: second independent biquad history.
                    l = self.left2.process(&coeff, l);
                }
                l
            }
            // P6: MG ladder family (tap pole count; variants tune drive/res).
            FilterMode::MgL6 => self.ladder.process(input, cutoff, resonance, sample_rate, 1, 0.0),
            FilterMode::MgL12 => self.ladder.process(input, cutoff, resonance, sample_rate, 2, 0.0),
            FilterMode::MgL18 => self.ladder.process(input, cutoff, resonance, sample_rate, 3, 0.0),
            FilterMode::MgL24 | FilterMode::LadderMg => self.ladder.process(input, cutoff, resonance, sample_rate, 4, 0.0),
            FilterMode::LadderAcid => self.ladder.process(input, cutoff, resonance, sample_rate, 4, 0.4),
            FilterMode::LadderEMS => self.ladder.process(input, cutoff, resonance * 0.7, sample_rate, 4, 0.1),
            FilterMode::DirtyMg => self.ladder.process(input, cutoff, resonance, sample_rate, 4, 1.0),
            // P6: SVF family — biquad cascade (12=1 biquad, 18=+one-pole, 24=2 biquads).
            FilterMode::L12 | FilterMode::L18 | FilterMode::L24
            | FilterMode::H12 | FilterMode::H18 | FilterMode::H24
            | FilterMode::B12 | FilterMode::B24 => {
                let (base, order) = match self.mode {
                    FilterMode::L12 => (FilterMode::LP12, 1),
                    FilterMode::L18 => (FilterMode::LP12, 2),
                    FilterMode::L24 => (FilterMode::LP12, 3),
                    FilterMode::H12 => (FilterMode::HP12, 1),
                    FilterMode::H18 => (FilterMode::HP12, 2),
                    FilterMode::H24 => (FilterMode::HP12, 3),
                    FilterMode::B12 => (FilterMode::BP12, 1),
                    _ => (FilterMode::BP12, 3),
                };
                let coeff = Biquad::new(base, cutoff, resonance, sample_rate);
                let mut y = self.left.process(&coeff, input);
                if order == 2 {
                    let a = (1.0 - (-std::f32::consts::TAU * cutoff / sample_rate).exp()).clamp(0.0, 1.0);
                    self.extra_lp += a * (y - self.extra_lp);
                    // L18 adds a 6 dB lowpass; H18 adds a 6 dB highpass (y - lp).
                    y = if base == FilterMode::HP12 { y - self.extra_lp } else { self.extra_lp };
                } else if order == 3 {
                    y = self.left2.process(&coeff, y);
                }
                y
            }
            // P6: Multi dual-SVF (approximations; converter notes P-3 probe).
            FilterMode::MultiHP12 => {
                let hp = Biquad::new(FilterMode::HP12, cutoff, resonance, sample_rate);
                let y = self.left.process(&hp, input);
                let pk = Biquad::new(FilterMode::BP12, cutoff, resonance, sample_rate);
                self.multi.process(&pk, y)
            }
            FilterMode::MultiLH12 => {
                let lp = Biquad::new(FilterMode::LP12, cutoff, resonance, sample_rate);
                let y = self.left.process(&lp, input);
                let hp = Biquad::new(FilterMode::HP12, cutoff, resonance, sample_rate);
                self.multi.process(&hp, y)
            }
        }
    }

    /// Reset all histories (e.g. on note-off or reset).
    pub fn reset(&mut self) {
        self.left = BiquadState::default();
        self.right = BiquadState::default();
        self.left2 = BiquadState::default();
        self.right2 = BiquadState::default();
        self.legacy = 0.0;
        self.ladder.reset();
        self.extra_lp = 0.0;
        self.multi = BiquadState::default();
    }
}

/// 4x-oversampled drive with constant group delay (Prompt 09). At drive=0 the
/// nonlinear term is identity, so output is the input delayed by D samples;
/// latency is constant across drive/bypass/mix/modes (no comb on mix changes).
pub const DRIVE_DELAY: usize = 1;
#[derive(Debug, Clone, Copy, Default)]
pub struct DriveState {
    prev: f32,
    box_sum: f32,
    box_n: usize,
    delay: [f32; DRIVE_DELAY],
    di: usize,
}
impl DriveState {
    pub fn process(&mut self, input: f32, drive_db: f32) -> f32 {
        if drive_db <= 0.0 {
            // Exact identity at zero: pure constant delay, no coloring.
            self.box_sum = 0.0;
            self.box_n = 0;
            self.prev = input;
            let d = self.delay[self.di];
            self.delay[self.di] = input;
            self.di = (self.di + 1) % DRIVE_DELAY.max(1);
            return d;
        }
        // 4x linear upsample + saturate + box decimate (alias reduction).
        for k in 1..=4 {
            let t = k as f32 / 4.0;
            let x = self.prev + (input - self.prev) * t;
            self.box_sum += sat(x, drive_db);
            self.box_n += 1;
        }
        self.prev = input;
        let out = if self.box_n >= 4 {
            let v = self.box_sum / 4.0;
            self.box_sum = 0.0;
            self.box_n = 0;
            v
        } else {
            0.0
        };
        // Constant alignment delay.
        let d = self.delay[self.di];
        self.delay[self.di] = out;
        self.di = (self.di + 1) % DRIVE_DELAY.max(1);
        d
    }
}
fn sat(x: f32, drive_db: f32) -> f32 {
    if drive_db <= 0.0 {
        return x;
    }
    let amount = drive_db / 24.0;
    let gain = 10.0_f32.powf(drive_db / 20.0);
    (1.0 - amount) * x + amount * (gain * x).tanh() / gain.tanh()
}

/// Drive stage (pre-filter saturation). Identity at zero.
pub fn drive(input: f32, drive_db: f32) -> f32 {
    if drive_db <= 0.0 {
        return input;
    }
    let amount = drive_db / 24.0;
    let gain = 10.0_f32.powf(drive_db / 20.0);
    let tanh_gain = gain.tanh();
    (1.0 - amount) * input + amount * (gain * input).tanh() / tanh_gain
}

/// Mix stage: `(1-mix)*dry + mix*processed`.
pub fn mix(dry: f32, processed: f32, mix: f32) -> f32 {
    (1.0 - mix) * dry + mix * processed
}

#[cfg(test)]
mod prompt09_tests {
    use super::*;

    #[test]
    fn drive_zero_is_identity_after_constant_delay() {
        let mut d = DriveState::default();
        let mut prev = 0.0f32;
        for i in 0..200 {
            let x = (i as f32 * 0.05).sin();
            let y = d.process(x, 0.0);
            if i >= DRIVE_DELAY {
                assert!((y - prev).abs() < 1e-6, "i {} y {} prev {}", i, y, prev);
            }
            prev = x;
        }
    }

    #[test]
    fn lp24_steeper_than_lp12() {
        let mut f12 = Filter { mode: FilterMode::LP12, ..Default::default() };
        let mut f24 = Filter { mode: FilterMode::LP24, ..Default::default() };
        // measure stopband gain at 8 kHz with cutoff 1 kHz
        let mut g12 = 0.0f32; let mut g24 = 0.0f32;
        for i in 0..4000 {
            let x = (2.0 * std::f32::consts::PI * 8000.0 * i as f32 / 48000.0).sin();
            let a = f12.process(x, 1000.0, 0.0, 48000.0);
            let b = f24.process(x, 1000.0, 0.0, 48000.0);
            if i > 2000 { g12 += a * a; g24 += b * b; }
        }
        assert!(g24 < g12 * 0.5, "LP24 must be steeper: {} vs {}", g24, g12);
    }

    #[test]
    fn bp_unity_peak_at_cutoff() {
        let mut f = Filter { mode: FilterMode::BP12, ..Default::default() };
        let mut peak = 0.0f32;
        for i in 0..8000 {
            let x = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin();
            let y = f.process(x, 1000.0, 0.5, 48000.0);
            if i > 4000 { peak = peak.max(y.abs()); }
        }
        assert!((peak - 1.0).abs() < 0.1, "BP peak {} should be ~1", peak);
    }

    #[test]
    fn mix_zero_is_dry() {
        assert_eq!(mix(0.7, 0.2, 0.0), 0.7);
        assert_eq!(mix(0.7, 0.2, 1.0), 0.2);
    }
}

#[cfg(test)]
mod p6_tests {
    use super::*;

    fn stopband_gain(mode: FilterMode, cutoff: f32, res: f32, tone_hz: f32) -> f32 {
        let mut f = Filter { mode, ..Default::default() };
        let mut g = 0.0f32;
        for i in 0..6000 {
            let x = (2.0 * std::f32::consts::PI * tone_hz * i as f32 / 48000.0).sin();
            let y = f.process(x, cutoff, res, 48000.0);
            if i > 3000 { g += y * y; }
        }
        g
    }

    #[test]
    fn ladder_slope_increases_with_poles() {
        let g6 = stopband_gain(FilterMode::MgL6, 1000.0, 0.0, 8000.0);
        let g18 = stopband_gain(FilterMode::MgL18, 1000.0, 0.0, 8000.0);
        let g24 = stopband_gain(FilterMode::MgL24, 1000.0, 0.0, 8000.0);
        assert!(g24 < g18 && g18 < g6, "ladder slope must steepen: 6={g6} 18={g18} 24={g24}");
    }

    #[test]
    fn ladder_resonance_peak_emerges() {
        // Gain near cutoff rises with resonance (feedback peak).
        let low = stopband_gain(FilterMode::MgL24, 1000.0, 0.0, 1000.0);
        let high = stopband_gain(FilterMode::MgL24, 1000.0, 0.9, 1000.0);
        assert!(high > low * 1.2, "resonance must add a peak: low={low} high={high}");
    }

    #[test]
    fn ladder_stable_at_full_resonance() {
        let mut f = Filter { mode: FilterMode::MgL24, ..Default::default() };
        let mut max = 0.0f32;
        for i in 0..20000 {
            let x = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48000.0).sin();
            let y = f.process(x, 1000.0, 1.0, 48000.0);
            assert!(y.is_finite(), "ladder blew up at sample {i}");
            max = max.max(y.abs());
        }
        assert!(max < 8.0, "ladder must stay bounded at full res: {max}");
    }

    #[test]
    fn svf_low_slope_increases_with_order() {
        let g12 = stopband_gain(FilterMode::L12, 1000.0, 0.0, 8000.0);
        let g18 = stopband_gain(FilterMode::L18, 1000.0, 0.0, 8000.0);
        let g24 = stopband_gain(FilterMode::L24, 1000.0, 0.0, 8000.0);
        assert!(g24 < g18 && g18 < g12, "SVF low slope: 12={g12} 18={g18} 24={g24}");
    }

    #[test]
    fn svf_high_passes_high_attenuates_low() {
        let low = stopband_gain(FilterMode::H24, 1000.0, 0.0, 200.0);
        let high = stopband_gain(FilterMode::H24, 1000.0, 0.0, 8000.0);
        assert!(high > low * 4.0, "HP must pass high and reject low: low={low} high={high}");
    }

    #[test]
    fn svf_h18_passband_stays_open() {
        // C1: H18 must add a 6 dB highpass, not roll off its own passband.
        let high = stopband_gain(FilterMode::H18, 1000.0, 0.0, 8000.0);
        let h12 = stopband_gain(FilterMode::H12, 1000.0, 0.0, 8000.0);
        let low = stopband_gain(FilterMode::H18, 1000.0, 0.0, 200.0);
        assert!(high > h12 * 0.5, "H18 passband must stay open: {high} vs H12 {h12}");
        assert!(high > low * 4.0, "H18 must reject low: low={low} high={high}");
    }

    #[test]
    fn ladder_variants_stable_lowpass() {
        for m in [FilterMode::LadderMg, FilterMode::LadderAcid, FilterMode::LadderEMS, FilterMode::DirtyMg] {
            let pass = stopband_gain(m, 4000.0, 0.3, 500.0);
            let stop = stopband_gain(m, 4000.0, 0.3, 12000.0);
            assert!(pass > stop, "{m:?} must be lowpass: pass={pass} stop={stop}");
        }
    }
}
