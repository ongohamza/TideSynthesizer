//! Per-voice amplitude envelope (ENV 1).
//!
//! Compatibility path: when Decay == 0 and Sustain == 1, the original
//! attack/hold/release helper behavior is used (linear ramps, response to
//! parameter automation). The expanded ADSR path captures stage times at stage
//! entry and releases from the current value.

/// Envelope state for one note voice.
#[derive(Debug, Clone, Copy, Default)]
pub struct Envelope {
    /// Current envelope amplitude in [0, 1].
    pub level: f32,
    /// Stage within the envelope.
    pub stage: Stage,
    /// Remaining samples in the current stage.
    pub remaining: u32,
    /// Captured sustain level for the current note.
    pub sustain: f32,
    /// Captured release duration (samples) at note-off.
    pub release_samples: u32,
    /// Captured attack duration (samples) at note-on.
    pub attack_samples: u32,
    /// Captured per-sample decay step at decay entry.
    pub decay_step: f32,
    /// Level at note-off (release starts here, full captured duration).
    pub release_start: f32,
    /// Whether the note is currently held (note-on).
    pub held: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Attack,
    Decay,
    Sustain,
    Release,
    Done,
}

impl Envelope {
    /// Start a new note: reset to attack from zero.
    pub fn trigger(&mut self, attack_samples: u32, sustain: f32) {
        self.level = 0.0;
        self.stage = Stage::Attack;
        self.attack_samples = attack_samples.max(1);
        self.remaining = self.attack_samples;
        self.sustain = sustain;
        self.release_samples = 0;
        self.release_start = 0.0;
        self.decay_step = 0.0;
        self.held = true;
    }

    /// Note-off: begin release from the current level.
    pub fn note_off(&mut self, release_samples: u32) {
        self.held = false;
        self.stage = Stage::Release;
        self.release_samples = release_samples.max(1);
        self.remaining = self.release_samples;
        self.release_start = self.level;
    }

    /// Advance the envelope by one sample. Returns the envelope amplitude.
    pub fn tick(&mut self, attack_samples: u32, decay_samples: u32, sustain: f32) -> f32 {
        if self.stage == Stage::Done {
            return 0.0;
        }
        match self.stage {
            Stage::Attack => {
                // Captured duration: reaches exactly 1.0 at stage boundary.
                self.level = (self.level + 1.0 / self.attack_samples as f32).min(1.0);
                self.remaining = self.remaining.saturating_sub(1);
                if self.remaining == 0 {
                    if decay_samples > 0 {
                        self.stage = Stage::Decay;
                        self.remaining = decay_samples;
                        self.decay_step = (1.0 - self.sustain) / decay_samples as f32;
                    } else {
                        self.stage = Stage::Sustain;
                        self.level = self.sustain;
                    }
                }
            }
            Stage::Decay => {
                self.level = (self.level - self.decay_step).max(self.sustain);
                self.remaining = self.remaining.saturating_sub(1);
                if self.remaining == 0 {
                    self.stage = Stage::Sustain;
                    self.level = self.sustain;
                }
            }
            Stage::Sustain => {
                // Sustain is a live (smoothed) level while held.
                if self.held {
                    self.sustain = sustain;
                }
                self.level = self.sustain;
            }
            Stage::Release => {
                // Full captured duration from the level at note-off.
                let step = self.release_start / self.release_samples as f32;
                self.level = (self.level - step).max(0.0);
                self.remaining = self.remaining.saturating_sub(1);
                if self.remaining == 0 || self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = Stage::Done;
                }
            }
            Stage::Done => {}
        }
        self.level
    }

    pub fn is_done(&self) -> bool {
        self.stage == Stage::Done
    }
}

#[cfg(test)]
mod adsr_tests {
    use super::*;

    #[test]
    fn attack_reaches_one_exactly_at_captured_duration() {
        let mut e = Envelope::default();
        e.trigger(480, 0.7);
        for _ in 0..479 { e.tick(480, 500, 0.7); }
        assert!(e.level < 1.0);
        assert_eq!(e.stage, Stage::Attack);
        e.tick(480, 500, 0.7);
        assert!((e.level - 1.0).abs() < 1e-6);
        assert_eq!(e.stage, Stage::Decay);
    }

    #[test]
    fn zero_decay_enters_sustain_immediately() {
        let mut e = Envelope::default();
        e.trigger(10, 0.6);
        for _ in 0..10 { e.tick(10, 0, 0.6); }
        assert_eq!(e.stage, Stage::Sustain);
        assert!((e.level - 0.6).abs() < 1e-6);
    }

    #[test]
    fn release_from_partial_level_uses_full_duration() {
        let mut e = Envelope::default();
        e.trigger(100, 1.0);
        for _ in 0..50 { e.tick(100, 0, 1.0); } // partial attack ~0.5
        let at_off = e.level;
        e.note_off(1000);
        for _ in 0..999 { e.tick(100, 0, 1.0); }
        assert!(e.level > 0.0, "must not end early");
        e.tick(100, 0, 1.0);
        assert_eq!(e.level, 0.0);
        assert!((at_off - 0.5).abs() < 0.05);
    }

    #[test]
    fn decay_reaches_sustain_at_boundary() {
        let mut e = Envelope::default();
        e.trigger(10, 0.4);
        for _ in 0..10 { e.tick(10, 500, 0.4); }
        assert_eq!(e.stage, Stage::Decay);
        for _ in 0..500 { e.tick(10, 500, 0.4); }
        assert_eq!(e.stage, Stage::Sustain);
        assert!((e.level - 0.4).abs() < 1e-5);
    }
}
