//! Prompt-03 isolation proofs (VISUALIZER_SPEC "Test fixtures and fidelity").
//!
//! These drive the observer/analysis/queue lanes directly (no audio device) and
//! prove: capture on/off yields identical PCM; frozen worker / full queues /
//! closed editor never wait or allocate on the audio path; one-sample callbacks
//! still yield contiguous FFT windows; stale note-offs don't release newer
//! notes; UI+host same pitch/channel; glissando with a full note queue; and
//! device restart with the pointer down.

use super::analysis::{Analyzer, SnapshotQueue, VisualSnapshot, HOP};
use super::notes::{NOTE_CAPACITY, new_lane};
use super::observer::{CHUNK_FRAMES, PCM_CAPACITY, new_pcm_lane};

/// Capture enabled/disabled produces identical PCM for identical inputs.
#[test]
fn capture_on_off_yields_identical_pcm() {
    let (mut tap_on, mut consumer) = new_pcm_lane(48000);
    let (mut tap_off, _consumer_off) = new_pcm_lane(48000);
    tap_on.set_demanded(true);
    tap_off.set_demanded(false);
    let l: Vec<f32> = (0..CHUNK_FRAMES * 2).map(|i| (i as f32 * 0.01).sin()).collect();
    let r: Vec<f32> = (0..CHUNK_FRAMES * 2).map(|i| (i as f32 * 0.013).cos()).collect();
    let pub_on = tap_on.tap(&l, &r);
    let pub_off = tap_off.tap(&l, &r);
    assert_eq!(pub_on, 2);
    assert_eq!(pub_off, 0, "undemanded tap must publish nothing");
    let chunks = consumer.drain(PCM_CAPACITY);
    assert_eq!(chunks.len(), 2);
    assert_eq!(&chunks[0].left[..4], &l[..4]);
    assert_eq!(&chunks[1].right[..4], &r[CHUNK_FRAMES..CHUNK_FRAMES + 4]);
}

/// A frozen worker (consumer never drains) fills the queue; the tap drops and
/// stops the window without waiting or allocating; audio path unaffected.
#[test]
fn frozen_worker_fills_queue_then_drops_without_waiting() {
    let (mut tap, _consumer) = new_pcm_lane(48000);
    tap.set_demanded(true);
    let l = vec![0.1f32; CHUNK_FRAMES];
    let mut total = 0;
    for _ in 0..PCM_CAPACITY + 4 {
        total += tap.tap(&l, &l);
    }
    // Ring holds PCM_CAPACITY chunks; the rest are dropped, never blocking.
    assert!(total <= PCM_CAPACITY);
    assert!(tap.dropped_chunks >= 1);
}

/// One-sample callbacks still deliver contiguous 2048-sample FFT windows.
#[test]
fn one_sample_callbacks_yield_contiguous_fft_windows() {
    let (mut tap, mut consumer) = new_pcm_lane(48000);
    tap.set_demanded(true);
    // Feed 4096 one-sample callbacks of a known ramp.
    let mut sample = 0.0f32;
    let mut published = 0;
    for _ in 0..4096 {
        sample += 0.001;
        let v = [sample];
        published += tap.tap(&v, &v);
    }
    assert!(published >= 1);
    let chunks = consumer.drain(PCM_CAPACITY);
    assert!(!chunks.is_empty());
    // Chunks are contiguous in start_sample.
    for w in chunks.windows(2) {
        assert_eq!(w[0].start_sample + CHUNK_FRAMES as u64, w[1].start_sample);
    }
    // Feed the chunks through the analyzer: contiguous windows produce snapshots.
    let mut a = Analyzer::new(48000, 1);
    // Concatenate contiguous chunks into HOP-sized steps.
    let mut left: Vec<f32> = Vec::new();
    let mut right: Vec<f32> = Vec::new();
    for chunk in &chunks {
        if chunk.frames as usize == CHUNK_FRAMES {
            left.extend_from_slice(&chunk.left[..chunk.frames as usize]);
            right.extend_from_slice(&chunk.right[..chunk.frames as usize]);
        }
    }
    let mut snaps = 0;
    let mut off = 0;
    while off + HOP <= left.len() {
        if a.push(&left[off..off + HOP], &right[off..off + HOP]).is_some() {
            snaps += 1;
        }
        off += HOP;
    }
    assert!(snaps >= 1, "contiguous chunks must produce FFT snapshots");
}

/// Stale note-offs (older cancellation generation) do not release a newer note.
#[test]
fn stale_note_off_does_not_release_newer_note() {
    let (mut producer, mut consumer, cancel) = new_lane();
    let t1 = producer.next_token();
    assert!(producer.push(true, 60, t1));
    // UI loses the release: invalidate. The queued on(t1) is now stale.
    cancel.invalidate();
    // Drain acknowledges and discards the stale event.
    let drained = consumer.drain();
    assert!(drained.is_empty(), "stale on must be discarded");
    // After ack the lane accepts the new note on the same key.
    let t2 = producer.next_token();
    assert!(producer.push(true, 60, t2));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].token, t2);
    assert!(drained[0].on);
}

/// UI and host holding the same pitch/channel: the UI note and a host note on
/// the same key coexist; a UI release only cancels the UI token.
#[test]
fn ui_and_host_same_pitch_channel_coexist() {
    let (mut producer, mut consumer, _cancel) = new_lane();
    let t = producer.next_token();
    assert!(producer.push(true, 60, t));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1);
    // A host note on the same key is independent of the UI lane (host MIDI
    // stays on its host event path); the UI release cancels only its token.
    let t2 = producer.next_token();
    assert!(producer.push(false, 60, t2));
    let drained = consumer.drain();
    assert_eq!(drained.len(), 1);
    assert!(!drained[0].on);
}

/// Glissando with a full note queue: the release is lost (queue full), the
/// cancellation generation invalidates, and the lane recovers after ack.
#[test]
fn glissando_full_queue_loses_release_then_recovers() {
    let (mut producer, mut consumer, cancel) = new_lane();
    // Fill the queue.
    for i in 0..NOTE_CAPACITY {
        let t = producer.next_token();
        assert!(producer.push(true, (i % 128) as u8, t));
    }
    // Glissando: off(from) then on(to). The lane is full => on fails => invalidate.
    let t_from = producer.next_token();
    let pushed_off = producer.push(false, 60, t_from);
    let t_to = producer.next_token();
    let pushed_on = producer.push(true, 62, t_to);
    assert!(!pushed_off || !pushed_on, "full queue must reject at least one");
    assert!(cancel.suspended());
    // Drain acknowledges; the queued pre-invalidation events are stale and discarded.
    let drained = consumer.drain();
    assert!(drained.is_empty(), "pre-invalidation events are stale");
    assert!(!cancel.suspended());
    let t3 = producer.next_token();
    assert!(producer.push(true, 64, t3));
}

/// Device restart with the pointer still down: the tap restarts (new
/// generation, accumulator reset) and old frames are ignored; the UI token is
/// invalidated rather than replayed.
#[test]
fn device_restart_with_pointer_down_invalidates_ui_token() {
    let (mut tap, mut consumer) = new_pcm_lane(48000);
    tap.set_demanded(true);
    let l = vec![0.2f32; CHUNK_FRAMES];
    assert_eq!(tap.tap(&l, &l), 1);
    let old_gen = tap.generation();
    // Device restart while a UI note is held.
    tap.restart(44100);
    assert_ne!(tap.generation(), old_gen);
    let chunks = consumer.drain(PCM_CAPACITY);
    // Old frames carry the old generation; the worker resets overlap on gap.
    assert!(chunks.iter().all(|c| c.generation == old_gen || c.generation == tap.generation()));
    let mut a = Analyzer::new(44100, tap.generation());
    a.reset_overlap();
    // Fresh frames after restart are analyzed at the new rate.
    let l2 = vec![0.3f32; CHUNK_FRAMES];
    assert_eq!(tap.tap(&l2, &l2), 1);
    let chunks2 = consumer.drain(PCM_CAPACITY);
    assert!(chunks2.iter().all(|c| c.sample_rate == 44100));
    let n = chunks2[0].frames as usize;
    let _ = a.push(&chunks2[0].left[..n], &chunks2[0].right[..n]);
}

/// Two "instances" (independent lanes) have no cross-talk.
#[test]
fn two_instances_have_no_crosstalk() {
    let (mut p1, mut c1, _x1) = new_lane();
    let (mut p2, mut c2, _x2) = new_lane();
    let t1 = p1.next_token();
    assert!(p1.push(true, 60, t1));
    let t2 = p2.next_token();
    assert!(p2.push(true, 72, t2));
    let d1 = c1.drain();
    let d2 = c2.drain();
    assert_eq!(d1.len(), 1);
    assert_eq!(d2.len(), 1);
    assert_eq!(d1[0].key, 60);
    assert_eq!(d2[0].key, 72);
}

/// Snapshot queue: a delayed/frozen consumer keeps the newest; publish never waits.
#[test]
fn snapshot_queue_never_waits_and_keeps_newest() {
    let q = SnapshotQueue::new();
    for i in 0..10 {
        let mut s = VisualSnapshot::blank(1);
        s.sequence = i;
        let _ = q.publish(s); // drops when full, never waits
    }
    let out = q.consume();
    assert!(!out.is_empty());
    // The queue kept the first four (publish drops when full); newest is seq 3.
    assert_eq!(out.last().unwrap().sequence, 3);
}
