//! Oscillator A/B with bounded unison and phase warp.
//!
//! Both oscillators share the same note identity and amplitude envelope.
//! OSC B is another sound layer inside the same note, not another note voice.

/// Per-oscillator state (one note).
#[derive(Debug, Clone, Copy, Default)]
pub struct Oscillator {
    /// Phase in [0, 1).
    pub phase: f32,
    /// Increment (cycles per sample).
    pub increment: f32,
}

/// Pitch calculation for a subvoice.
///
/// `key` is the MIDI key. `oct`/`semi` are transposition. `fine_cents` is the
/// fine offset. `detune_cents` is the unison detune. `bend_semitones` is the
/// pitch-bend offset. Returns the frequency in Hz.
pub fn frequency(
    key: u8,
    oct: i32,
    semi: i32,
    fine_cents: f32,
    detune_cents: f32,
    bend_semitones: f32,
) -> f32 {
    let semitones = key as f32 - 69.0 + 12.0 * oct as f32 + semi as f32
        + (fine_cents + detune_cents) / 100.0
        + bend_semitones;
    440.0 * 2.0_f32.powf(semitones / 12.0)
}

/// Phase warp: read the periodic waveform at a warped phase.
///
/// `q = phase + (0.95*warp/(2*pi))*sin(2*pi*phase)`.
/// At warp=0 this is the original phase.
pub fn warp_phase(phase: f32, warp: f32) -> f32 {
    if warp <= 0.0 {
        return phase;
    }
    let q = phase + (0.95 * warp / (2.0 * std::f32::consts::PI)) * (2.0 * std::f32::consts::PI * phase).sin();
    q.fract()
}

/// Unison subvoice parameters for subvoice `i` of `n`.
/// Returns (detune_cents, pan, gain_l, gain_r).
pub fn unison_subvoice(i: usize, n: usize) -> (f32, f32, f32, f32) {
    if n <= 1 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let u = 2.0 * i as f32 / (n - 1) as f32 - 1.0;
    let detune = 7.0 * u;
    let pan = 0.8 * u;
    let gain_l = std::f32::consts::SQRT_2 * ((pan + 1.0) * std::f32::consts::FRAC_PI_4).cos();
    let gain_r = std::f32::consts::SQRT_2 * ((pan + 1.0) * std::f32::consts::FRAC_PI_4).sin();
    (detune, pan, gain_l, gain_r)
}

/// Oscillator gains for a given unison count. Returns (gain_l, gain_r) per
/// subvoice; the caller sums `subvoice * channel_gain` and divides by `n`.
pub fn unison_gains(n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|i| {
        let (_, _, gl, gr) = unison_subvoice(i, n);
        (gl, gr)
    }).collect()
}
