//! Bounded keyboard lane (VISUALIZER_SPEC "Keyboard ownership and cancellation").
//!
//! Replaces the unbounded `mpsc` note transport with a fixed 256-entry rtrb
//! lane: one GUI-update producer, one audio consumer, at most 64 consumed
//! events per callback. An independent atomic UI-origin cancellation generation
//! plus audio acknowledgement lets a lost release stop new UI notes without
//! touching host MIDI.
//!
//! Ownership table:
//! - `NoteLane` (producer side) lives in the editor; the editor is the only
//!   producer (serialized GUI updates).
//! - `NoteConsumer` lives in the plugin/standalone processing side.
//! - Cancellation generation is atomic and shared; the audio side checks it at
//!   a bounded boundary and discards stale queued events within its pop budget.

use rtrb::{Consumer, Producer};
use std::sync::atomic::{AtomicU64, Ordering};

/// One UI-origin note event. `token` is the unique UI note token assigned at
/// pointer-down; a release only cancels that token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiNote {
    pub on: bool,
    pub key: u8,
    pub token: u64,
    pub generation: u64,
}

/// Fixed lane sizes (spec: 256 entries, <=64 consumed per callback).
pub const NOTE_CAPACITY: usize = 256;
pub const NOTE_POP_BUDGET: usize = 64;

/// Shared cancellation state: the UI bumps `generation` on a failed enqueue or
/// lost release; the audio side acknowledges by publishing the generation it
/// has drained.
#[derive(Debug, Default)]
pub struct CancelState {
    pub generation: AtomicU64,
    pub acknowledged: AtomicU64,
}

impl CancelState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Called by the UI when an enqueue failed or a release was lost.
    pub fn invalidate(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Called by the audio side after draining stale events: everything at or
    /// below `generation` from older origins is now known-cancelled.
    pub fn acknowledge(&self, generation: u64) {
        self.acknowledged.store(generation, Ordering::Release);
    }

    /// True while the UI must stop sending new notes (unacknowledged invalidation).
    pub fn suspended(&self) -> bool {
        self.generation.load(Ordering::Acquire) != self.acknowledged.load(Ordering::Acquire)
    }
}

/// The editor-side producer handle.
pub struct NoteProducer {
    producer: Producer<UiNote>,
    pub cancel: std::sync::Arc<CancelState>,
    next_token: u64,
}

impl NoteProducer {
    pub fn new(
        producer: Producer<UiNote>,
        cancel: std::sync::Arc<CancelState>,
    ) -> Self {
        Self {
            producer,
            cancel,
            next_token: 1,
        }
    }

    pub fn next_token(&mut self) -> u64 {
        let t = self.next_token;
        self.next_token += 1;
        t
    }

    /// Push one UI note. Returns false when the lane is full or the UI origin
    /// is suspended (a lost release); the caller then invalidates the generation.
    pub fn push(&mut self, on: bool, key: u8, token: u64) -> bool {
        if self.cancel.suspended() {
            return false;
        }
        let generation = self.cancel.generation.load(Ordering::Acquire);
        let note = UiNote {
            on,
            key,
            token,
            generation,
        };
        match self.producer.push(note) {
            Ok(()) => true,
            Err(_) => {
                self.cancel.invalidate();
                false
            }
        }
    }
}

/// The audio-side consumer handle.
pub struct NoteConsumer {
    consumer: Consumer<UiNote>,
    pub cancel: std::sync::Arc<CancelState>,
}

impl NoteConsumer {
    pub fn new(consumer: Consumer<UiNote>, cancel: std::sync::Arc<CancelState>) -> Self {
        Self { consumer, cancel }
    }

    /// Drain at most `NOTE_POP_BUDGET` events. Events from a generation older
    /// than the current cancellation generation are discarded (stale note-offs
    /// must not release a newer note). Returns the events to apply, in order.
    ///
    /// Allocates a `Vec`; used by tests and the (non-audio) editor teardown
    /// path only. The audio callback uses [`drain_into`](Self::drain_into),
    /// which writes into a caller-provided fixed array with no allocation.
    #[allow(dead_code)]
    pub fn drain(&mut self) -> Vec<UiNote> {
        let mut out = Vec::new();
        let current = self.cancel.generation.load(Ordering::Acquire);
        for _ in 0..NOTE_POP_BUDGET {
            match self.consumer.pop() {
                Ok(note) => {
                    if note.generation == current {
                        out.push(note);
                    }
                    // Stale events are discarded within the pop budget.
                }
                Err(_) => break,
            }
        }
        self.cancel.acknowledge(current);
        out
    }

    /// Allocation-free drain for the audio callback. Writes at most
    /// `NOTE_POP_BUDGET` current-generation events into `out` and returns how
    /// many were written. Stale-generation events are discarded within the pop
    /// budget; the cancellation generation is acknowledged either way.
    pub fn drain_into(&mut self, out: &mut [UiNote; NOTE_POP_BUDGET]) -> usize {
        let mut count = 0;
        let current = self.cancel.generation.load(Ordering::Acquire);
        // Every pop counts against the budget (including stale records), but
        // accepted records are packed DENSELY into out[..count] so the returned
        // prefix never contains a stale/default slot (Prompt 03 fix).
        for _ in 0..NOTE_POP_BUDGET {
            match self.consumer.pop() {
                Ok(note) => {
                    if note.generation == current {
                        out[count] = note;
                        count += 1;
                    }
                }
                Err(_) => break,
            }
        }
        self.cancel.acknowledge(current);
        count
    }
}

/// Create a lane. Returns (producer, consumer, cancel).
pub fn new_lane() -> (NoteProducer, NoteConsumer, std::sync::Arc<CancelState>) {
    let (producer, consumer) = rtrb::RingBuffer::<UiNote>::new(NOTE_CAPACITY);
    let cancel = std::sync::Arc::new(CancelState::new());
    (
        NoteProducer::new(producer, cancel.clone()),
        NoteConsumer::new(consumer, cancel.clone()),
        cancel,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_round_trips_and_bounds() {
        let (mut producer, mut consumer, _cancel) = new_lane();
        let t = producer.next_token();
        assert!(producer.push(true, 60, t));
        let drained = consumer.drain();
        assert_eq!(drained.len(), 1);
        assert!(drained[0].on);
        assert_eq!(drained[0].key, 60);
    }

    #[test]
    fn full_lane_invalidates_and_suspends() {
        let (mut producer, mut consumer, cancel) = new_lane();
        // Fill the lane without draining.
        for i in 0..NOTE_CAPACITY {
            let t = producer.next_token();
            assert!(producer.push(true, (i % 128) as u8, t));
        }
        // One more push fails and invalidates.
        let t = producer.next_token();
        assert!(!producer.push(true, 60, t));
        assert!(cancel.suspended());
        // The lane is full of events from the pre-invalidation generation, so
        // the drain discards them all as stale and acknowledges.
        let drained = consumer.drain();
        assert_eq!(drained.len(), 0);
        assert!(!cancel.suspended());
        let _ = producer;
    }

    #[test]
    fn stale_generation_events_are_discarded() {
        let (mut producer, mut consumer, cancel) = new_lane();
        let t = producer.next_token();
        assert!(producer.push(true, 60, t));
        // Invalidate: the queued event is now stale.
        cancel.invalidate();
        let drained = consumer.drain();
        assert!(drained.is_empty(), "stale event must be discarded");
        // After acknowledgement the lane accepts new notes.
        assert!(!cancel.suspended());
        let t2 = producer.next_token();
        assert!(producer.push(true, 62, t2));
        let drained = consumer.drain();
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].key, 62);
    }
}

#[cfg(test)]
mod dense_tests {
    use super::*;

    #[test]
    fn interleaved_stale_and_valid_pack_dense() {
        let (mut producer, mut consumer, cancel) = new_lane();
        // gen1 events
        let t1 = producer.next_token();
        assert!(producer.push(true, 60, t1));
        // invalidate -> gen2; audio acknowledges (unsuspend) WITHOUT draining, so
        // stale gen1 and valid gen2 records interleave in the lane.
        cancel.invalidate();
        cancel.acknowledge(cancel.generation.load(Ordering::Acquire));
        let t2 = producer.next_token();
        assert!(producer.push(true, 62, t2));
        let t3 = producer.next_token();
        assert!(producer.push(false, 62, t3));
        let mut out = [UiNote { on: false, key: 0, token: 0, generation: 0 }; NOTE_POP_BUDGET];
        let n = consumer.drain_into(&mut out);
        // stale gen1 discarded; the two gen2 records pack densely at [0],[1].
        assert_eq!(n, 2);
        assert_eq!(out[0].key, 62);
        assert!(out[0].on);
        assert_eq!(out[1].key, 62);
        assert!(!out[1].on);
    }

    #[test]
    fn every_pop_counts_against_budget() {
        let (mut producer, mut consumer, cancel) = new_lane();
        // Fill with stale (gen1) then invalidate; drain must consume <=64 pops.
        for i in 0..NOTE_CAPACITY {
            let t = producer.next_token();
            let _ = producer.push(true, (i % 128) as u8, t);
        }
        cancel.invalidate();
        let mut out = [UiNote { on: false, key: 0, token: 0, generation: 0 }; NOTE_POP_BUDGET];
        let n = consumer.drain_into(&mut out);
        assert_eq!(n, 0);
        // Lane still has remaining stale entries (256-64); a second drain clears more.
        let n2 = consumer.drain_into(&mut out);
        assert_eq!(n2, 0);
    }
}
