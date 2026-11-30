// The loop implements one function at a time. These defaults make the seed playable.
pub fn bright(fundamental: f32, third: f32, fifth: f32) -> f32 { fundamental * 0.62 + third * 0.24 + fifth * 0.12 }
pub fn blend(left: f32, right: f32, position: f32) -> f32 { left + (right - left) * position }
pub fn attack(level: f32, step: f32) -> f32 { (level + step).min(1.0) }
pub fn release(level: f32, step: f32) -> f32 { (level - step).max(0.0) }
pub fn lowpass(previous: f32, sample: f32, alpha: f32) -> f32 { previous + (sample - previous) * alpha }
