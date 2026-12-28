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
    /// Prepared periodic custom curve (appended; existing indices unchanged).
    #[id = "custom"]
    Custom,
}

/// LFO state.
#[derive(Debug, Clone)]
pub struct Lfo {
    /// Phase in [0, 1).
    pub phase: f32,
    /// Previous smoothed output.
    pub prev_output: f32,
    /// Enable ramp (0..1).
    pub enable: f32,
    /// Prepared periodic custom curve LUT (1024), immutable shared.
    pub custom: std::sync::Arc<[f32; 1024]>,
}
impl Default for Lfo {
    fn default() -> Self {
        Self { phase: 0.0, prev_output: 0.0, enable: 0.0, custom: default_custom_lut() }
    }
}
/// Default custom curve = sine-like periodic LUT with linked endpoints.
pub fn default_custom_lut() -> std::sync::Arc<[f32; 1024]> {
    let mut lut = [0.0f32; 1024];
    for i in 0..1024 {
        lut[i] = (2.0 * std::f32::consts::PI * i as f32 / 1024.0).sin();
    }
    std::sync::Arc::new(lut)
}
/// Build a validated periodic custom LUT from 2..32 control points (x increasing,
/// endpoints equal y). Off-RT preparation; returns None on invalid input.
pub fn build_custom_lut(points: &[(f32, f32)]) -> Option<std::sync::Arc<[f32; 1024]>> {
    if points.len() < 2 || points.len() > 32 {
        return None;
    }
    if (points[0].1 - points[points.len() - 1].1).abs() > 1e-4 {
        return None;
    }
    for w in points.windows(2) {
        if w[1].0 <= w[0].0 || w[0].1.abs() > 1.0 || w[1].1.abs() > 1.0 {
            return None;
        }
    }
    let mut lut = [0.0f32; 1024];
    for i in 0..1024 {
        let x = i as f32 / 1024.0;
        // piecewise linear periodic interpolation
        let mut y = points[0].1;
        for w in points.windows(2) {
            if x >= w[0].0 && x <= w[1].0 {
                let t = (x - w[0].0) / (w[1].0 - w[0].0);
                y = w[0].1 + (w[1].1 - w[0].1) * t;
                break;
            }
        }
        lut[i] = y;
    }
    Some(std::sync::Arc::new(lut))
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
            LfoShape::Custom => {
                let idx = ((p.fract()) * 1024.0) as usize % 1024;
                self.custom[idx]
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

/// One tempo-sync note division shared by the built-in delay and reverb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncDivision {
    /// Short readout label (e.g. "1/8", "1/8D" = dotted, "1/8T" = triplet).
    pub label: &'static str,
    /// Length in quarter-note beats (1/4 note = 1 beat, a bar = 4 beats).
    pub beats: f32,
}

/// Ordered shortest-to-longest note ladder. Dotted = x1.5, triplet = x2/3.
pub const SYNC_DIVISIONS: &[SyncDivision] = &[
    SyncDivision { label: "1/16T", beats: 0.25 * 2.0 / 3.0 },
    SyncDivision { label: "1/16", beats: 0.25 },
    SyncDivision { label: "1/16D", beats: 0.25 * 1.5 },
    SyncDivision { label: "1/8T", beats: 0.5 * 2.0 / 3.0 },
    SyncDivision { label: "1/8", beats: 0.5 },
    SyncDivision { label: "1/8D", beats: 0.5 * 1.5 },
    SyncDivision { label: "1/4T", beats: 2.0 / 3.0 },
    SyncDivision { label: "1/4", beats: 1.0 },
    SyncDivision { label: "1/4D", beats: 1.5 },
    SyncDivision { label: "1/2T", beats: 4.0 / 3.0 },
    SyncDivision { label: "1/2", beats: 2.0 },
    SyncDivision { label: "1/2D", beats: 3.0 },
    SyncDivision { label: "1 BAR", beats: 4.0 },
    SyncDivision { label: "2 BARS", beats: 8.0 },
    SyncDivision { label: "4 BARS", beats: 16.0 },
];

/// Built-in delay options stop at 1 bar so the 2 s buffer can serve them.
pub const DELAY_DIV_COUNT: i32 = 13;
/// Built-in reverb options go up to 4 bars.
pub const REVERB_DIV_COUNT: i32 = 15;

/// Length in seconds of sync division `index` at `bpm`.
pub fn sync_division_seconds(bpm: f32, index: usize) -> f32 {
    let d = SYNC_DIVISIONS
        .get(index)
        .copied()
        .unwrap_or(SYNC_DIVISIONS[4]);
    d.beats * 60.0 / bpm.max(1.0)
}

/// Readout label for sync division `index`.
pub fn sync_division_label(index: i32) -> &'static str {
    let idx = index.clamp(0, SYNC_DIVISIONS.len() as i32 - 1) as usize;
    SYNC_DIVISIONS[idx].label
}

/// Parse a sync division label (case-insensitive, e.g. "1/8D") to its index.
pub fn sync_division_from_label(s: &str) -> Option<i32> {
    let t = s.trim();
    SYNC_DIVISIONS
        .iter()
        .position(|d| d.label.eq_ignore_ascii_case(t))
        .map(|i| i as i32)
}

#[cfg(test)]
mod prompt10_tests {
    use super::*;

    #[test]
    fn synced_eighth_at_120_is_4hz() {
        assert!((synced_frequency(120.0, 8, 0) - 4.0).abs() < 1e-6);
        assert!((synced_frequency(120.0, 4, 0) - 2.0).abs() < 1e-6);
        // dotted 1/8 = 1.5x beats -> 4/1.5 Hz
        assert!((synced_frequency(120.0, 8, 1) - 4.0 / 1.5).abs() < 1e-5);
        // triplet 1/8 = 2/3x beats -> 6 Hz
        assert!((synced_frequency(120.0, 8, 2) - 6.0).abs() < 1e-5);
    }

    #[test]
    fn custom_lut_validates_and_is_periodic() {
        assert!(build_custom_lut(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]).is_some());
        assert!(build_custom_lut(&[(0.0, 0.0), (1.0, 0.5)]).is_none()); // endpoints differ
        assert!(build_custom_lut(&[(0.0, 0.0)]).is_none()); // too few
        assert!(build_custom_lut(&[(0.0, 0.0), (0.5, 2.0), (1.0, 0.0)]).is_none()); // out of range
        let lut = build_custom_lut(&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]).unwrap();
        assert!((lut[0] - lut[1023]).abs() < 0.01); // linked endpoints
    }

    #[test]
    fn phase_offset_shifts_output() {
        let mut a = Lfo::default();
        let mut b = Lfo::default();
        let mut da = 0.0;
        let mut db = 0.0;
        for _ in 0..2000 {
            da = a.tick(1.0, 0.0, 48000.0, 0.0, LfoShape::Sine, true);
            db = b.tick(1.0, 0.0, 48000.0, 90.0, LfoShape::Sine, true);
        }
        assert!((da - db).abs() > 0.1, "phase offset must shift output");
    }

    #[test]
    fn sync_division_ladder_lengths_and_labels() {
        // 1/8 straight = half a quarter note = 0.25 s at 120 BPM.
        let eighth = SYNC_DIVISIONS.iter().position(|d| d.label == "1/8").unwrap();
        assert!((sync_division_seconds(120.0, eighth) - 0.25).abs() < 1e-6);
        // Dotted 1/8 = 1.5x, triplet 1/8 = 2/3x.
        let eighth_d = SYNC_DIVISIONS.iter().position(|d| d.label == "1/8D").unwrap();
        let eighth_t = SYNC_DIVISIONS.iter().position(|d| d.label == "1/8T").unwrap();
        assert!((sync_division_seconds(120.0, eighth_d) - 0.375).abs() < 1e-6);
        assert!((sync_division_seconds(120.0, eighth_t) - 0.25 * 2.0 / 3.0).abs() < 1e-6);
        // 1/4 at 120 = 0.5 s, 1 bar = 2 s; tempo doubling halves every length.
        let quarter = SYNC_DIVISIONS.iter().position(|d| d.label == "1/4").unwrap();
        let bar = SYNC_DIVISIONS.iter().position(|d| d.label == "1 BAR").unwrap();
        assert!((sync_division_seconds(120.0, quarter) - 0.5).abs() < 1e-6);
        assert!((sync_division_seconds(120.0, bar) - 2.0).abs() < 1e-6);
        assert!((sync_division_seconds(240.0, bar) - 1.0).abs() < 1e-6);
        // Labels round-trip through the string parser (case-insensitive).
        for (i, d) in SYNC_DIVISIONS.iter().enumerate() {
            assert_eq!(sync_division_from_label(d.label), Some(i as i32));
            assert_eq!(sync_division_from_label(&d.label.to_lowercase()), Some(i as i32));
        }
        assert_eq!(sync_division_from_label("nonsense"), None);
    }
}
