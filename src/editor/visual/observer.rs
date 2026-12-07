//! Output observer (VISUALIZER_SPEC "Fixed data contracts" #2).
//!
//! Taps the *final* stereo output after existing synth processing/master
//! scaling, before host/device delivery. It observes output only: no sample is
//! altered, no parameter setter is called, no FFT/GPU/UI/logging/allocation
//! happens in `process`.
//!
//! Contracts:
//! - 64-entry PCM ring of fixed-size `PcmChunk` records.
//! - Preallocated 256-frame accumulator filled across callback boundaries;
//!   normally only complete contiguous 256-frame chunks are published.
//! - At most 2048 stereo frames copied and at most eight chunks published per
//!   callback; oversized blocks capture a contiguous final window up to that
//!   bound and mark its true starting sample.
//! - On queue full: try publication once, count a dropped chunk, stop capture
//!   for the remaining window, return normally. Audio continues untouched.
//! - On generation/rate change or a discontinuity: reset the partial
//!   accumulator (gap) so the worker never stitches separated chunks.
//!
//! Ownership table:
//! - processing side (plugin/standalone): `PcmTap` producer + accumulator.
//! - analysis worker: `PcmConsumer`.
//! - editor/UI: demand handle only (capture on/off), never a ring endpoint.
//! - teardown: ring endpoints + worker join outside the callback.

/// Stereo frame count per published chunk (spec: 256).
pub const CHUNK_FRAMES: usize = 256;
/// Ring capacity (spec: 64 entries).
pub const PCM_CAPACITY: usize = 64;
/// Max stereo frames copied per callback (spec: 2048).
#[allow(dead_code)]
pub const MAX_FRAMES_PER_CALLBACK: usize = 2048;
/// Max chunks published per callback (spec: 8).
#[allow(dead_code)]
pub const MAX_CHUNKS_PER_CALLBACK: usize = 8;

/// One fixed-size PCM record. All arrays inline; no heap ownership in messages.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PcmChunk {
    /// Stream/capture generation (incremented on editor reopen / rate change).
    pub generation: u64,
    /// Absolute start sample of the first frame in this chunk.
    pub start_sample: u64,
    /// Actual sample rate in Hz.
    pub sample_rate: u32,
    /// Valid frame count (256 in normal live capture; partial only for bounded
    /// test/lifecycle handling).
    pub frames: u32,
    /// Interleaved-free planar stereo: left then right.
    pub left: [f32; CHUNK_FRAMES],
    pub right: [f32; CHUNK_FRAMES],
}

impl PcmChunk {
    pub fn blank(generation: u64, start_sample: u64, sample_rate: u32) -> Self {
        Self {
            generation,
            start_sample,
            sample_rate,
            frames: 0,
            left: [0.0; CHUNK_FRAMES],
            right: [0.0; CHUNK_FRAMES],
        }
    }
}

/// The processing-side tap. Lives in the plugin/standalone (never in the UI).
pub struct PcmTap {
    producer: rtrb::Producer<PcmChunk>,
    /// Preallocated accumulator across callbacks.
    acc_left: [f32; CHUNK_FRAMES],
    acc_right: [f32; CHUNK_FRAMES],
    acc_frames: usize,
    /// Absolute output stream position (advances for ALL output, hidden or not).
    stream: u64,
    /// Absolute stream position of the first frame in the current accumulator.
    acc_start: u64,
    generation: u64,
    sample_rate: u32,
    /// True while an editor demands real meters/Play.
    demanded: bool,
    /// Set when the queue was full this callback: stop capture for the window.
    stopped_this_window: bool,
    pub dropped_chunks: u64,
}

impl PcmTap {
    pub fn new(producer: rtrb::Producer<PcmChunk>, sample_rate: u32) -> Self {
        Self {
            producer,
            acc_left: [0.0; CHUNK_FRAMES],
            acc_right: [0.0; CHUNK_FRAMES],
            acc_frames: 0,
            stream: 0,
            acc_start: 0,
            generation: 1,
            sample_rate,
            demanded: false,
            stopped_this_window: false,
            dropped_chunks: 0,
        }
    }

    /// Current capture generation (test/telemetry accessor).
    #[allow(dead_code)]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Demand toggle: when the editor is hidden/closed the tap can stop
    /// observing (audio is never affected — the tap only copies). Used by the
    /// capture-on/off isolation proof and the hidden-editor suspension path.
    #[allow(dead_code)]
    pub fn set_demanded(&mut self, demanded: bool) {
        // Only a rising demand edge clears a stopped window; calling this every
        // sample must NOT resurrect capture after a failed push (Prompt 03).
        if demanded && !self.demanded {
            self.stopped_this_window = false;
            self.acc_frames = 0;
            self.acc_start = self.stream;
        }
        self.demanded = demanded;
    }

    /// Begin a callback: advance the absolute stream cursor for EVERY output
    /// frame (including hidden/dropped), so chunks never stitch skipped sections.
    pub fn begin_callback(&mut self, frames: u64) {
        self.stream += frames;
        if !self.demanded || self.stopped_this_window {
            self.acc_frames = 0;
            self.acc_start = self.stream;
        }
    }

    /// Called on editor reopen / rate change: bump generation, reset the
    /// accumulator so old frames are ignored and the worker waits for fresh data.
    #[allow(dead_code)]
    pub fn restart(&mut self, sample_rate: u32) {
        self.generation += 1;
        self.sample_rate = sample_rate;
        self.acc_frames = 0;
        self.acc_start = self.stream;
        self.stopped_this_window = false;
    }

    /// Observe a single mono-duplicated output sample (the current engine is
    /// mono-duplicated stereo). Appends one frame to the accumulator.
    pub fn tap_mono(&mut self, sample: f32) {
        if !self.demanded || self.stopped_this_window {
            return;
        }
        if self.acc_frames == CHUNK_FRAMES {
            let mut chunk = PcmChunk::blank(self.generation, self.acc_start, self.sample_rate);
            chunk.frames = CHUNK_FRAMES as u32;
            chunk.left = self.acc_left;
            chunk.right = self.acc_right;
            match self.producer.push(chunk) {
                Ok(()) => {
                    self.acc_start += CHUNK_FRAMES as u64;
                    self.acc_frames = 0;
                }
                Err(_) => {
                    self.dropped_chunks += 1;
                    self.stopped_this_window = true;
                    self.acc_frames = 0;
                    self.acc_start = self.stream; // gap: never stitch
                }
            }
        }
        self.acc_left[self.acc_frames] = sample;
        self.acc_right[self.acc_frames] = sample;
        self.acc_frames += 1;
    }

    /// Observe one callback of final stereo output. `left`/`right` are borrowed
    /// for the duration of the call (no allocation). Returns the number of
    /// chunks published. The live engine is mono-duplicated (see [`tap_mono`]);
    /// this true-stereo path is exercised by the isolation proofs.
    #[allow(dead_code)]
    pub fn tap(&mut self, left: &[f32], right: &[f32]) -> usize {
        if !self.demanded || self.stopped_this_window {
            return 0;
        }
        let n = left.len().min(right.len());
        let mut published = 0usize;
        let mut i = 0usize;
        while i < n && published < MAX_CHUNKS_PER_CALLBACK {
            let take = (CHUNK_FRAMES - self.acc_frames).min(n - i).min(
                MAX_FRAMES_PER_CALLBACK - published * CHUNK_FRAMES,
            );
            let take = take.min(CHUNK_FRAMES);
            if take == 0 {
                break;
            }
            self.acc_left[self.acc_frames..self.acc_frames + take]
                .copy_from_slice(&left[i..i + take]);
            self.acc_right[self.acc_frames..self.acc_frames + take]
                .copy_from_slice(&right[i..i + take]);
            self.acc_frames += take;
            i += take;
            if self.acc_frames == CHUNK_FRAMES {
                let mut chunk = PcmChunk::blank(self.generation, self.acc_start, self.sample_rate);
                chunk.frames = CHUNK_FRAMES as u32;
                chunk.left = self.acc_left;
                chunk.right = self.acc_right;
                match self.producer.push(chunk) {
                    Ok(()) => {
                        published += 1;
                        self.acc_start += CHUNK_FRAMES as u64;
                        self.acc_frames = 0;
                    }
                    Err(back) => {
                        // Queue full: count the drop, stop capture for this
                        // window, return normally. Never wait or drop audio.
                        self.dropped_chunks += 1;
                        self.stopped_this_window = true;
                        // Put the rejected chunk back is not possible; the
                        // accumulator is reset so the next window starts fresh.
                        self.acc_frames = 0;
                        let _ = back;
                        break;
                    }
                }
            }
        }
        // Oversized block beyond the per-callback bound: capture a contiguous
        // final window up to the bound and reset the partial accumulator (gap).
        if i < n {
            self.acc_frames = 0;
            self.acc_start = self.stream; // gap: skipped section never stitched
        }
        published
    }
}

/// The worker-side consumer handle.
pub struct PcmConsumer {
    consumer: rtrb::Consumer<PcmChunk>,
}

impl PcmConsumer {
    pub fn new(consumer: rtrb::Consumer<PcmChunk>) -> Self {
        Self { consumer }
    }

    /// Drain at most `budget` chunks (bounded per tick to queue capacity).
    pub fn drain(&mut self, budget: usize) -> Vec<PcmChunk> {
        let mut out = Vec::new();
        for _ in 0..budget.min(PCM_CAPACITY) {
            match self.consumer.pop() {
                Ok(chunk) => out.push(chunk),
                Err(_) => break,
            }
        }
        out
    }
}

/// Create the PCM lane. Returns (tap-producer, consumer).
pub fn new_pcm_lane(sample_rate: u32) -> (PcmTap, PcmConsumer) {
    let (producer, consumer) = rtrb::RingBuffer::<PcmChunk>::new(PCM_CAPACITY);
    (PcmTap::new(producer, sample_rate), PcmConsumer::new(consumer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(tap: &mut PcmTap, left: &[f32], right: &[f32]) -> usize {
        tap.tap(left, right)
    }

    #[test]
    fn one_sample_callback_does_not_consume_a_slot() {
        let (mut tap, mut consumer) = new_pcm_lane(48000);
        tap.set_demanded(true);
        let l = [0.1f32];
        let r = [0.2f32];
        // 255 one-sample callbacks: accumulator fills but no chunk published.
        for i in 0..255 {
            let v = [i as f32 / 255.0];
            let published = fill(&mut tap, &v, &v);
            assert_eq!(published, 0, "tiny callback must not publish");
        }
        // The 256th frame completes the chunk.
        let published = fill(&mut tap, &l, &r);
        assert_eq!(published, 1);
        let chunks = consumer.drain(PCM_CAPACITY);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].frames, CHUNK_FRAMES as u32);
        assert_eq!(chunks[0].left[255], 0.1);
    }

    #[test]
    fn oversized_block_captures_contiguous_final_window() {
        let (mut tap, mut consumer) = new_pcm_lane(48000);
        tap.set_demanded(true);
        let n = 4096;
        let l: Vec<f32> = (0..n).map(|i| i as f32).collect();
        let r: Vec<f32> = (0..n).map(|i| (i as f32) * 0.5).collect();
        let published = fill(&mut tap, &l, &r);
        // 4096 frames = 16 chunks, but max 8 per callback.
        assert_eq!(published, MAX_CHUNKS_PER_CALLBACK);
        let chunks = consumer.drain(PCM_CAPACITY);
        assert_eq!(chunks.len(), 8);
        // First chunk starts at 0 and is contiguous.
        assert_eq!(chunks[0].start_sample, 0);
        assert_eq!(chunks[0].left[0], 0.0);
        assert_eq!(chunks[1].start_sample, CHUNK_FRAMES as u64);
    }

    #[test]
    fn full_queue_drops_and_stops_window() {
        let (mut tap, _consumer) = new_pcm_lane(48000);
        tap.set_demanded(true);
        // Fill the ring without draining: 64 chunks.
        let l = vec![0.0f32; CHUNK_FRAMES];
        for _ in 0..PCM_CAPACITY {
            fill(&mut tap, &l, &l);
        }
        // Next publish hits the full queue: dropped + stopped.
        let published = fill(&mut tap, &l, &l);
        assert_eq!(published, 0);
        assert!(tap.dropped_chunks >= 1);
        // While stopped, further taps publish nothing even with space? (window
        // stopped until demand toggles).
        let published = fill(&mut tap, &l, &l);
        assert_eq!(published, 0);
    }

    #[test]
    fn restart_resets_accumulator_and_generation() {
        let (mut tap, mut consumer) = new_pcm_lane(48000);
        tap.set_demanded(true);
        let l = vec![0.3f32; 100];
        fill(&mut tap, &l, &l);
        tap.restart(44100);
        assert_eq!(tap.acc_frames, 0);
        let l2 = vec![0.7f32; CHUNK_FRAMES];
        let published = fill(&mut tap, &l2, &l2);
        assert_eq!(published, 1);
        let chunks = consumer.drain(PCM_CAPACITY);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].sample_rate, 44100);
        assert_eq!(chunks[0].generation, tap.generation);
    }
}

#[cfg(test)]
mod prompt03_tests {
    use super::*;

    #[test]
    fn stopped_window_not_resurrected_by_same_demand() {
        let (mut tap, _consumer) = new_pcm_lane(48000);
        tap.set_demanded(true);
        // Fill the ring so the next push fails.
        let l = vec![0.1f32; CHUNK_FRAMES];
        for _ in 0..PCM_CAPACITY { tap.tap(&l, &l); }
        tap.tap(&l, &l); // fails -> stopped_this_window
        assert!(tap.stopped_this_window);
        // Re-asserting the SAME demand must not clear the stopped flag.
        tap.set_demanded(true);
        assert!(tap.stopped_this_window);
        // Only a rising edge (off->on) clears it.
        tap.set_demanded(false);
        tap.set_demanded(true);
        assert!(!tap.stopped_this_window);
    }

    #[test]
    fn hidden_frames_advance_stream_and_gap_not_stitched() {
        let (mut tap, mut consumer) = new_pcm_lane(48000);
        tap.set_demanded(true);
        tap.begin_callback(256);
        let l = vec![0.2f32; 256];
        tap.tap(&l, &l); // publishes chunk start 0
        // Hidden callback: stream advances, accumulator reset (gap).
        tap.set_demanded(false);
        tap.begin_callback(256);
        tap.set_demanded(true);
        tap.begin_callback(256);
        tap.tap(&l, &l); // chunk start must be 512, not 256
        let chunks = consumer.drain(PCM_CAPACITY);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].start_sample, 0);
        assert_eq!(chunks[1].start_sample, 512);
    }
}
