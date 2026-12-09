//! P11: Sample oscillator playback (one-shot/loop) + SFZ key/velocity zone
//! selection. Sample data is a shared Arc preloaded off-RT (content registry);
//! playback is alloc-free per sample with fractional interpolation.

use std::sync::Arc;
use crate::engine::content::{SampleData, SfzInstrument, SfzRegion};

/// Fractional read of a (possibly stereo) sample, averaged to mono.
fn read_sample(data: &SampleData, pos: f64) -> f32 {
    let ch = data.channels.max(1) as usize;
    let frames = data.samples.len() / ch;
    if frames == 0 {
        return 0.0;
    }
    let p = pos.clamp(0.0, (frames - 1) as f64);
    let i0 = p.floor() as usize;
    let i1 = (i0 + 1).min(frames - 1);
    let fr = (p - i0 as f64) as f32;
    let mut a = 0.0;
    let mut b = 0.0;
    for c in 0..ch {
        a += data.samples[i0 * ch + c];
        b += data.samples[i1 * ch + c];
    }
    (a / ch as f32) * (1.0 - fr) + (b / ch as f32) * fr
}

/// Per-voice sample player. `inc` is the phase increment in source samples per
/// output sample (pitch / sample-rate ratio). One-shot stops at `end`; loop wraps.
#[derive(Clone)]
pub struct SamplePlayer {
    data: Arc<SampleData>,
    pos: f64,
    start: usize,
    end: usize,
    looping: bool,
    gain: f32,
    finished: bool,
}
impl SamplePlayer {
    pub fn new(data: Arc<SampleData>, start: usize, end: usize, looping: bool, gain: f32) -> Self {
        let frames = data.samples.len() / data.channels.max(1) as usize;
        let end = end.min(frames);
        let start = start.min(end.saturating_sub(1));
        let finished = end == 0;
        Self { data, pos: start as f64, start, end, looping, gain, finished }
    }
    pub fn is_finished(&self) -> bool {
        self.finished
    }
    pub fn process(&mut self, inc: f64) -> f32 {
        if self.finished || self.end == 0 {
            return 0.0;
        }
        // M1: a non-finite or non-positive increment would poison/DC-stick the
        // voice forever; retire it instead.
        if !inc.is_finite() || inc <= 0.0 {
            self.finished = true;
            return 0.0;
        }
        let s = read_sample(&self.data, self.pos);
        self.pos += inc;
        if self.pos >= self.end as f64 {
            if self.looping && self.end > self.start {
                // Wrap preserving the fractional overshoot (click-free at matched
                // loop points). Note: when end==frames the i1 neighbor clamps to
                // the last frame (a bounded micro-discontinuity at fractional inc,
                // not a click); matched loops with end<frames are seamless.
                let span = (self.end - self.start) as f64;
                self.pos = self.start as f64 + (self.pos - self.end as f64).rem_euclid(span);
            } else {
                self.finished = true;
            }
        }
        s * self.gain
    }
    pub fn reset(&mut self) {
        self.pos = self.start as f64;
        self.finished = false;
    }
}

/// Select the first SFZ region whose key/velocity zone contains the note.
pub fn select_region(inst: &SfzInstrument, key: u8, vel: u8) -> Option<&SfzRegion> {
    inst.regions.iter().find(|r| key >= r.lokey && key <= r.hikey && vel >= r.lovel && vel <= r.hivel)
}

/// Pitch increment for a note relative to the region's pitch_keycenter, accounting
/// for the sample's native rate vs the output rate.
pub fn pitch_inc(key: u8, keycenter: u8, sample_rate: u32, out_rate: f32) -> f64 {
    let semis = key as f64 - keycenter as f64;
    2.0_f64.powf(semis / 12.0) * (sample_rate as f64 / out_rate as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_sample(frames: usize, cycles: f64) -> Arc<SampleData> {
        let mut v = Vec::with_capacity(frames);
        for i in 0..frames {
            v.push((std::f64::consts::TAU * cycles * i as f64 / frames as f64).sin() as f32);
        }
        Arc::new(SampleData { sample_rate: 48000, channels: 1, samples: v })
    }

    #[test]
    fn oneshot_plays_then_stops() {
        let data = sine_sample(100, 1.0);
        let mut p = SamplePlayer::new(data, 0, 100, false, 1.0);
        let mut nonzero = 0;
        for _ in 0..200 {
            let s = p.process(1.0);
            if s.abs() > 1e-6 { nonzero += 1; }
        }
        assert!(p.is_finished(), "one-shot must finish");
        assert!(nonzero <= 101, "one-shot must not play past end: {nonzero}");
        assert!(nonzero > 50, "one-shot must play the sample: {nonzero}");
    }

    #[test]
    fn loop_wraps_clickfree() {
        // A whole number of cycles over the loop span -> boundary matches.
        let data = sine_sample(1000, 10.0);
        let mut p = SamplePlayer::new(data, 0, 1000, true, 1.0);
        let mut prev = 0.0f32;
        let mut max_jump = 0.0f32;
        for i in 0..5000 {
            let s = p.process(1.0);
            if i > 0 { max_jump = max_jump.max((s - prev).abs()); }
            prev = s;
        }
        assert!(!p.is_finished(), "loop must not finish");
        // Adjacent-sample jump of a 10-cycle/1000-sample sine is ~0.063; a click
        // would be far larger. Allow generous margin.
        assert!(max_jump < 0.2, "loop must be click-free: {max_jump}");
    }

    #[test]
    fn zone_key_vel_selection() {
        let inst = SfzInstrument {
            regions: vec![
                SfzRegion { lokey: 0, hikey: 59, pitch_keycenter: 36, lovel: 0, hivel: 127, sample: "low.wav".into() },
                SfzRegion { lokey: 60, hikey: 127, pitch_keycenter: 60, lovel: 0, hivel: 63, sample: "hi_soft.wav".into() },
                SfzRegion { lokey: 60, hikey: 127, pitch_keycenter: 60, lovel: 64, hivel: 127, sample: "hi_hard.wav".into() },
            ],
        };
        assert_eq!(select_region(&inst, 40, 100).unwrap().sample, "low.wav");
        assert_eq!(select_region(&inst, 60, 30).unwrap().sample, "hi_soft.wav");
        assert_eq!(select_region(&inst, 72, 100).unwrap().sample, "hi_hard.wav");
    }

    #[test]
    fn pitch_inc_law() {
        // Same key as center, native rate == out rate -> inc 1.
        assert!((pitch_inc(60, 60, 48000, 48000.0) - 1.0).abs() < 1e-9);
        // One octave up -> inc 2.
        assert!((pitch_inc(72, 60, 48000, 48000.0) - 2.0).abs() < 1e-9);
        // Sample at 96k played at 48k -> inc 2 (half speed).
        assert!((pitch_inc(60, 60, 96000, 48000.0) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn hostile_inc_retires() {
        let data = sine_sample(100, 1.0);
        for inc in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            let mut p = SamplePlayer::new(data.clone(), 0, 100, true, 1.0);
            let s = p.process(inc);
            assert!(s == 0.0 && p.is_finished(), "hostile inc {inc} must retire");
        }
    }

    #[test]
    fn empty_sample_finished() {
        let data = Arc::new(SampleData { sample_rate: 48000, channels: 1, samples: vec![] });
        let p = SamplePlayer::new(data, 0, 0, true, 1.0);
        assert!(p.is_finished(), "empty sample must report finished");
    }

    #[test]
    fn fractional_inc_loop_stays_bounded() {
        let data = sine_sample(1000, 10.0);
        let mut p = SamplePlayer::new(data, 0, 1000, true, 1.0);
        for _ in 0..5000 {
            let s = p.process(0.7);
            assert!(s.is_finite() && s.abs() <= 1.001, "fractional loop bounded: {s}");
        }
        assert!(!p.is_finished());
    }
}
