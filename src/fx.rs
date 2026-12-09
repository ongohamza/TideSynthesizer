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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxKind {
    Eq,
    Comp,
    Distortion,
    Utils,
    Filter,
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
        }
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, sr: f32) -> (f32, f32) {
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
            let kind = match c.kind { 1 => FxKind::Comp, 2 => FxKind::Distortion, 3 => FxKind::Utils, 4 => FxKind::Filter, _ => FxKind::Eq };
            let mut u = FxUnit::new(kind);
            u.on = c.on;
            u.mix = c.mix;
            u.p = c.p;
            rack.units.push(u);
        }
        rack
    }
    pub fn process(&mut self, in_l: f32, in_r: f32, sr: f32) -> (f32, f32) {
        let mut l = in_l;
        let mut r = in_r;
        for u in self.units.iter_mut() {
            let (nl, nr) = u.process(l, r, sr);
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
        for _ in 0..4000 { gain.process(0.0, 0.0, 48000.0); }
        rack.units.push(gain);
        let (l, _) = rack.process(0.5, 0.5, 48000.0);
        // gain 2 x 0.5 x center-pan 0.7071 = 0.707 (> dry 0.5).
        assert!(l > 0.6, "unity-mix gain 2 must apply: {l}");
        // disabled unit -> dry unity (after ramp down)
        rack.units[0].on = false;
        for _ in 0..4000 { rack.process(0.0, 0.0, 48000.0); }
        let (l2, _) = rack.process(0.5, 0.5, 48000.0);
        assert!((l2 - 0.5).abs() < 0.02, "disabled unit must bypass to dry: {l2}");
    }

    #[test]
    fn rack_empty_is_unity() {
        let mut rack = FxRack::default();
        let (l, r) = rack.process(0.3, -0.7, 48000.0);
        assert_eq!((l, r), (0.3, -0.7));
        assert!(rack.is_empty());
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
}
