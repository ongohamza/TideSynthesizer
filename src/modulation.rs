//! Global LFO 1 — one modulation oscillator.
//!
//! Generates a bipolar control value (not an audible pitched oscillator).
//! OFF contributes zero, faded over 5 ms; its clock may continue so re-enabling
//! is predictable.

use nice_plug::params::enums::Enum;

/// LFO shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Enum)]
pub enum LfoShape {
    #[default]
    #[id = "sine"]
    Sine,
    #[id = "triangle"]
    Triangle,
    #[id = "saw-up"]
    SawUp,
    #[id = "saw-down"]
    SawDown,
    #[id = "square"]
    Square,
}

/// LFO state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lfo {
    /// Phase in [0, 1).
    pub phase: f32,
    /// Previous smoothed output.
    pub prev_output: f32,
    /// Enable ramp (0..1).
    pub enable: f32,
}

impl Lfo {
    /// Read the raw shape at phase `p` in [0, 1).
    pub fn shape(&self, shape: LfoShape, p: f32) -> f32 {
        let p = p.fract();
        match shape {
            LfoShape::Sine => (2.0 * std::f32::consts::PI * p).sin(),
            LfoShape::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
            LfoShape::SawUp => 2.0 * p - 1.0,
            LfoShape::SawDown => 1.0 - 2.0 * p,
            LfoShape::Square => {
                if p < 0.5 { 1.0 } else { -1.0 }
            }
        }
    }

    /// Advance the LFO by one sample and return the (smoothed) bipolar output.
    ///
    /// `frequency_hz` is the oscillation frequency in Hz. `smooth` is 0..1.
    /// `phase_offset_degrees` is added to the cycle phase.
    pub fn tick(
        &mut self,
        frequency_hz: f32,
        smooth: f32,
        sample_rate: f32,
        phase_offset_degrees: f32,
        shape: LfoShape,
        enabled: bool,
    ) -> f32 {
        // Advance phase.
        self.phase = (self.phase + frequency_hz / sample_rate).fract();

        // Enable ramp over ~5 ms.
        let ramp_step = 1.0 / (0.005 * sample_rate);
        if enabled {
            self.enable = (self.enable + ramp_step).min(1.0);
        } else {
            self.enable = (self.enable - ramp_step).max(0.0);
        }

        // Raw shape at the offset phase.
        let offset = phase_offset_degrees / 360.0;
        let raw = self.shape(shape, self.phase + offset);

        // Smoothing.
        let output = if smooth <= 0.0 {
            raw
        } else {
            let tau = 0.100 * smooth * smooth;
            let a = (-1.0 / (sample_rate * tau)).exp();
            (1.0 - a) * raw + a * self.prev_output
        };
        self.prev_output = output;

        output * self.enable
    }
}

/// Frequency in Hz for a synced division (e.g. 1/8) at `bpm`.
/// `denominator` is the division number (e.g. 8 for an eighth note).
/// `rhythm`: 0 = straight, 1 = dotted, 2 = triplet.
pub fn synced_frequency(bpm: f32, denominator: u32, rhythm: u8) -> f32 {
    let mut beats_per_cycle = 4.0 / denominator as f32;
    match rhythm {
        1 => beats_per_cycle *= 1.5,
        2 => beats_per_cycle *= 2.0 / 3.0,
        _ => {}
    }
    bpm / (60.0 * beats_per_cycle)
}
