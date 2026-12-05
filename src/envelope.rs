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
        self.remaining = attack_samples.max(1);
        self.sustain = sustain;
        self.release_samples = 0;
        self.held = true;
    }

    /// Note-off: begin release from the current level.
    pub fn note_off(&mut self, release_samples: u32) {
        self.held = false;
        self.stage = Stage::Release;
        self.remaining = release_samples.max(1);
        self.release_samples = release_samples.max(1);
    }

    /// Advance the envelope by one sample. Returns the envelope amplitude.
    pub fn tick(&mut self, attack_samples: u32, decay_samples: u32) -> f32 {
        if self.stage == Stage::Done {
            return 0.0;
        }
        match self.stage {
            Stage::Attack => {
                self.level = (self.level + 1.0 / attack_samples.max(1) as f32).min(1.0);
                self.remaining -= 1;
                if self.remaining == 0 {
                    if decay_samples > 0 {
                        self.stage = Stage::Decay;
                        self.remaining = decay_samples;
                    } else {
                        self.stage = Stage::Sustain;
                    }
                }
            }
            Stage::Decay => {
                let step = (1.0 - self.sustain) / decay_samples.max(1) as f32;
                self.level = (self.level - step).max(self.sustain);
                self.remaining -= 1;
                if self.remaining == 0 {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => {
                // Hold at sustain level until note-off.
                self.level = self.sustain;
            }
            Stage::Release => {
                let step = 1.0 / self.release_samples.max(1) as f32;
                self.level = (self.level - step).max(0.0);
                self.remaining -= 1;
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
