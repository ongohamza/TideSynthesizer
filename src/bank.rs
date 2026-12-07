use crate::{dsp, frames::FRAMES};
use crate::frames::TUNED_FRAMES;

pub const COUNT: usize = FRAMES.len() + 2;

pub fn position(shape: f32) -> (usize, usize, f32) {
    let index = shape.clamp(0., 1.) * (COUNT - 1) as f32;
    let left = index as usize;
    (left, (left + 1).min(COUNT - 1), index.fract())
}

pub fn sample(index: usize, phase: f32) -> f32 {
    sample_with(&FRAMES, index, phase)
}

/// Sample the tuned recovered bank (same sine/bright endpoints, tuned frames).
pub fn sample_tuned(index: usize, phase: f32) -> f32 {
    sample_with(&TUNED_FRAMES, index, phase)
}

/// Generic bank sample over an explicit frame set (seed or tuned).
pub fn sample_with(frames: &[[f32; 5]; 5], index: usize, phase: f32) -> f32 {
    if index == 0 {
        return phase.sin();
    }
    if index == COUNT - 1 {
        return dsp::bright(phase.sin(), (3. * phase).sin(), (5. * phase).sin());
    }
    frames[index - 1].iter().enumerate()
        .map(|(h, gain)| gain * (phase * (h + 1) as f32).sin())
        .sum()
}
