//! Serum-style oscillator layer (4 oscillators A/B/C/D).
//!
//! Feature set grounded in the Serum 2 User Guide oscillator section (pp.45-57):
//! WT POS smooth morph; unison 1-16 with DETUNE / BLEND / MODE (Linear, Super,
//! Exp, Inv, Random) / STACK (Off, 12, 12+7, Center-12, Center-24) / WIDTH;
//! warp modes (Off, Bend+/-/±, PWM, Sync, Asym, Mirror, Fold, Distortion, FM, AM,
//! RM); phase (+random), pan, level.

/// Base per-oscillator sound parameters.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OscBase {
    pub on: bool,
    pub oct: f32,
    pub semi: f32,
    pub fine: f32,
    pub bank: u8,
    pub pos: f32,
    pub warp: f32,
    pub unison: u8,
    pub gain: f32,
    /// P10: oscillator type (0 = wavetable, 1 = sub, 2 = noise).
    #[serde(default)]
    pub osc_type: u8,
    /// P10: sub shape / noise color index.
    #[serde(default)]
    pub shape: u8,
}
impl Default for OscBase {
    fn default() -> Self {
        Self { on: false, oct: 0.0, semi: 0.0, fine: 0.0, bank: 0, pos: 0.5, warp: 0.0, unison: 1, gain: 1.0, osc_type: 0, shape: 0 }
    }
}

/// Extra Serum per-oscillator controls.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OscExtra {
    pub warp_mode: u8,
    pub unison_mode: u8,
    pub stack: u8,
    pub width: f32,
    pub detune: f32,
    pub blend: f32,
    pub phase: f32,
    pub pan: f32,
    /// Randomize the start phase per subvoice (Serum RANDOM PHASE).
    #[serde(default)]
    pub random_phase: bool,
    /// Second warp slot (Serum WARP 2), applied after the first.
    #[serde(default)]
    pub warp2_mode: u8,
    #[serde(default)]
    pub warp2: f32,
}
impl Default for OscExtra {
    fn default() -> Self {
        Self { warp_mode: 0, unison_mode: 0, stack: 0, width: 0.8, detune: 7.0, blend: 0.75, phase: 0.0, pan: 0.0, random_phase: false, warp2_mode: 0, warp2: 0.0 }
    }
}

pub const WARP_MODES: [&str; 13] = [
    "Off", "Bend +", "Bend -", "Bend +/-", "PWM", "Sync", "Asym", "Mirror", "Fold", "Distort", "FM", "AM", "RM",
];
pub const UNISON_MODES: [&str; 5] = ["Linear", "Super", "Exp", "Inv", "Random"];
pub const STACK_MODES: [&str; 5] = ["Off", "12", "12+7", "C-12", "C-24"];

/// Deterministic per-voice random for Random detune mode.
fn rand01(i: usize) -> f32 {
    let x = (i as u32).wrapping_mul(2654435761) ^ 0x9E3779B9;
    ((x >> 8) & 0xFFFF) as f32 / 65535.0
}

/// Deterministic random start-phase offset for a subvoice (Serum RANDOM PHASE).
/// Varies by note/osc/subvoice; no RT allocation.
pub fn random_phase_offset(seed: usize) -> f32 {
    rand01(seed)
}

/// Unison subvoice: (detune_cents, stack_semitones, pan, gain_l, gain_r, level).
pub fn unison_voice(i: usize, n: usize, x: &OscExtra) -> (f32, f32, f32, f32, f32, f32) {
    if n <= 1 {
        let pan = x.pan.clamp(-1.0, 1.0);
        let gl = std::f32::consts::SQRT_2 * ((pan + 1.0) * std::f32::consts::FRAC_PI_4).cos();
        let gr = std::f32::consts::SQRT_2 * ((pan + 1.0) * std::f32::consts::FRAC_PI_4).sin();
        return (0.0, 0.0, pan, gl, gr, 1.0);
    }
    let u = 2.0 * i as f32 / (n - 1) as f32 - 1.0;
    let shaped = match x.unison_mode {
        1 => u * 0.6 + 0.4 * u * u * u,              // Super
        2 => u.signum() * ((u.abs() * 2.0).exp() - 1.0) / (2.0f32.exp() - 1.0), // Exp
        3 => u.signum() * (1.0 - u.abs()),          // Inv
        4 => rand01(i) * 2.0 - 1.0,                 // Random
        _ => u,                                     // Linear
    };
    let detune = x.detune * shaped;
    let stack = match x.stack {
        1 => 12.0 * (1 + (i % 3)) as f32,
        2 => [0.0, 7.0, 12.0][i % 3] + 12.0 * ((i / 3) % 3) as f32,
        3 => if i == n / 2 { -12.0 } else { 0.0 },
        4 => if i == n / 2 { -24.0 } else { 0.0 },
        _ => 0.0,
    };
    let pan = (x.width * u + x.pan).clamp(-1.0, 1.0);
    let gl = std::f32::consts::SQRT_2 * ((pan + 1.0) * std::f32::consts::FRAC_PI_4).cos();
    let gr = std::f32::consts::SQRT_2 * ((pan + 1.0) * std::f32::consts::FRAC_PI_4).sin();
    // BLEND: wet/dry between full unison and center-only.
    let center = if n % 2 == 1 { i == n / 2 } else { i == n / 2 || i == n / 2 - 1 };
    let level = if center { 1.0 } else { x.blend.clamp(0.0, 1.0) };
    (detune, stack, pan, gl, gr, level)
}

/// Warp a phase / sample per mode. `other` is the previous osc sample for FM/AM/RM.
pub fn warp_sample(mode: u8, phase: f32, amt: f32, base: f32, other: f32) -> (f32, f32) {
    // returns (warped_phase, sample_transform_gain_or_override)
    let a = amt.clamp(0.0, 1.0);
    match mode {
        1 => (super::oscillator::warp_phase(phase, a), base),
        2 => (super::oscillator::warp_phase(phase, -a), base),
        3 => (super::oscillator::warp_phase(phase, a * (phase - 0.5) * 2.0), base),
        4 => {
            // PWM: remap phase to a variable duty cycle
            let duty = (0.5 + 0.4 * a).clamp(0.05, 0.95);
            let q = if phase < duty { phase / duty * 0.5 } else { 0.5 + (phase - duty) / (1.0 - duty) * 0.5 };
            (q, base)
        }
        5 => ((phase * (1.0 + a * 3.0)).fract(), base), // Sync
        6 => ((phase + a * 0.3 * (phase * phase - phase)).fract(), base), // Asym
        7 => {
            let m = if phase < 0.5 { phase * 2.0 } else { (1.0 - phase) * 2.0 };
            (phase, base * (1.0 - a) + mirror_sample(base, m) * a)
        }
        8 => (phase, fold(base * (1.0 + a * 4.0))), // Fold
        9 => (phase, (base * (1.0 + a * 8.0)).tanh()), // Distort
        10 => ((phase + a * 0.2 * (2.0 * std::f32::consts::PI * phase * 2.0).sin()).fract(), base), // FM
        11 => (phase, base * (1.0 - a * 0.5 + a * 0.5 * other)), // AM
        12 => (phase, base * (0.3 + 0.7 * other.abs())), // RM
        _ => (phase, base),
    }
}

fn mirror_sample(base: f32, _m: f32) -> f32 {
    -base
}

/// Phase-domain warp map (modes that remap the read phase). Sample-transform
/// modes return the phase unchanged. Split from `warp_sample` so two warp slots
/// compose correctly: phases accumulate, then sample transforms apply in order.
pub fn warp_phase(mode: u8, phase: f32, amt: f32) -> f32 {
    let a = amt.clamp(0.0, 1.0);
    match mode {
        1 => super::oscillator::warp_phase(phase, a),
        2 => super::oscillator::warp_phase(phase, -a),
        3 => super::oscillator::warp_phase(phase, a * (phase - 0.5) * 2.0),
        4 => {
            let duty = (0.5 + 0.4 * a).clamp(0.05, 0.95);
            if phase < duty { phase / duty * 0.5 } else { 0.5 + (phase - duty) / (1.0 - duty) * 0.5 }
        }
        5 => (phase * (1.0 + a * 3.0)).fract(),
        6 => (phase + a * 0.3 * (phase * phase - phase)).fract(),
        10 => (phase + a * 0.2 * (2.0 * std::f32::consts::PI * phase * 2.0).sin()).fract(),
        _ => phase,
    }
}

/// Sample-domain warp transform (modes that modify the sample value). Phase-warp
/// modes return the sample unchanged.
pub fn warp_transform(mode: u8, base: f32, amt: f32, other: f32) -> f32 {
    let a = amt.clamp(0.0, 1.0);
    match mode {
        7 => base * (1.0 - 2.0 * a), // Mirror (polarity-flip blend)
        8 => fold(base * (1.0 + a * 4.0)),
        9 => (base * (1.0 + a * 8.0)).tanh(),
        11 => base * (1.0 - a * 0.5 + a * 0.5 * other),
        12 => base * (0.3 + 0.7 * other.abs()),
        _ => base,
    }
}

fn fold(x: f32) -> f32 {
    let mut v = x;
    while v > 1.0 || v < -1.0 {
        v = if v > 1.0 { 2.0 - v } else { -2.0 - v };
    }
    v
}