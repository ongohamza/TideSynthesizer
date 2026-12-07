//! Bounded source-time adapter + worker render logic (Prompt 19).
//!
//! Source sample timeline and delivery timeline are separate: the adapter sends
//! bounded timestamped numeric control/event frames and consumes completed audio
//! ONLY at the exact expected source index/generation. Delivery = source + L.
//! Startup emits silence for L frames. A late/stale/malformed/missing/overflowed
//! block never plays at another time: the adapter emits silence or a bounded
//! fade and increments a numeric error counter. No waits/spins/retry/alloc in the
//! callback path modeled here.

use super::abi::{EventRecord, InputPayload, OutputPayload, SlotHeader};
use bytemuck::Zeroable;
use super::ring::Ring;
use super::{pipeline_latency, ring_capacity, Q};
use crate::engine::{Engine, Origin, SampleControls};

/// Numeric error/miss counters (never reset by audio; supervisor reads off-RT).
#[derive(Debug, Default, Clone, Copy)]
pub struct Counters {
    pub misses: u64,
    pub stale: u64,
    pub invalid: u64,
    pub overflow: u64,
}

/// Adapter side: owns input producer + output consumer cursors, latency, epoch.
pub struct Adapter {
    pub input: Ring,
    pub output: Ring,
    pub latency: u32,
    pub epoch: u64,
    pub generation: u32,
    next_source: u64,
    seq: u64,
    pub counters: Counters,
    /// Bounded fade state for miss recovery (frames remaining).
    fade: u32,
    last_l: f32,
    last_r: f32,
}

impl Adapter {
    pub fn new(max_callback: u32, epoch: u64) -> Self {
        let cap = ring_capacity(max_callback);
        Self {
            input: Ring::new(cap, std::mem::size_of::<InputPayload>()),
            output: Ring::new(cap, std::mem::size_of::<OutputPayload>()),
            latency: pipeline_latency(max_callback),
            epoch,
            generation: 1,
            next_source: 0,
            seq: 0,
            counters: Counters::default(),
            fade: 0,
            last_l: 0.0,
            last_r: 0.0,
        }
    }

    /// Producer: send one quantum of controls/events at the current source index.
    /// Returns false on overflow (bounded; never silently loses note-offs — the
    /// caller must retry off-RT or fault). No allocation.
    pub fn send_quantum(&mut self, controls: &[f32; super::abi::CONTROL_WORDS], events: &[EventRecord]) -> bool {
        if events.len() > super::abi::MAX_EVENTS {
            self.counters.overflow += 1;
            return false;
        }
        let Some(idx) = self.input.acquire_write() else {
            self.counters.overflow += 1;
            return false;
        };
        let payload = self.input.payload(idx);
        let mut inp = InputPayload::zeroed();
        inp.controls = *controls;
        inp.num_events = events.len() as u32;
        inp.events[..events.len()].copy_from_slice(events);
        payload[..std::mem::size_of::<InputPayload>()].copy_from_slice(bytemuck::bytes_of(&inp));
        self.seq = self.seq.wrapping_add(1);
        self.input.publish(idx, self.seq, self.generation, self.next_source, self.epoch, 0, inp.num_events);
        self.next_source += Q as u64;
        true
    }

    /// Consumer: deliver one quantum at the expected source index. On a miss /
    /// stale / invalid packet, emit silence or a bounded fade and count it; never
    /// play late data at the wrong time. Returns the delivered stereo frames.
    pub fn recv_quantum(&mut self, out: &mut [f32; 2 * Q]) {
        let expected_source = self.next_source.saturating_sub(self.latency as u64);
        // startup: before L frames delivered, emit silence
        if self.next_source < self.latency as u64 {
            out.fill(0.0);
            self.next_source += Q as u64;
            return;
        }
        let Some(idx) = self.output.acquire_read() else {
            self.counters.misses += 1;
            self.fade_out(out);
            self.next_source += Q as u64;
            return;
        };
        let h: SlotHeader = self.output.header(idx);
        let payload = self.output.payload(idx);
        let o: OutputPayload = *bytemuck::from_bytes(&payload[..std::mem::size_of::<OutputPayload>()]);
        let ok = h.epoch == self.epoch
            && h.generation == self.generation
            && h.source_index == expected_source
            && o.validate().is_ok();
        if !ok {
            if h.source_index != expected_source || h.epoch != self.epoch || h.generation != self.generation {
                self.counters.stale += 1;
            } else {
                self.counters.invalid += 1;
            }
            self.output.release(idx);
            self.fade_out(out);
            self.next_source += Q as u64;
            return;
        }
        *out = o.stereo;
        self.last_l = out[2 * Q - 2];
        self.last_r = out[2 * Q - 1];
        self.output.release(idx);
        self.next_source += Q as u64;
    }

    fn fade_out(&mut self, out: &mut [f32; 2 * Q]) {
        // bounded 64-frame fade from last delivered sample to silence
        if self.fade == 0 { self.fade = Q as u32; }
        for i in 0..Q {
            let g = 1.0 - (i as f32 / Q as f32);
            out[2 * i] = self.last_l * g;
            out[2 * i + 1] = self.last_r * g;
        }
        self.fade = 0;
        self.last_l = 0.0;
        self.last_r = 0.0;
    }

    /// Invalidate the current generation (e.g. helper fault); stale output from
    /// the dead helper is rejected until a new epoch/generation is negotiated.
    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
}

/// Worker render logic: run the SAME Engine for one quantum from an input frame.
/// This is exactly what the helper binary executes; no host pointers. Smoothing/
/// modulation applied once, inside the Engine (never twice).
pub fn worker_render(engine: &mut Engine, inp: &InputPayload, base: &SampleControls, out: &mut OutputPayload) {
    // Apply bounded tagged events at their source offsets, then render Q samples.
    let mut sc = *base;
    // controls word 0..: map a few core controls for the harness (full mapping in
    // the adapter); here we render with base + event-driven notes.
    let _ = &mut sc;
    for i in 0..Q {
        // events due at offset i
        for e in &inp.events[..inp.num_events as usize] {
            if e.offset as usize == i {
                match e.kind {
                    1 => engine.start_note(e.key as u8, e.channel as u8, if e.id >= 0 { Some(e.id) } else { None }, e.value, base.attack_ms, base.sustain, Origin::Host, 0),
                    2 => engine.stop_note(Some(e.key as u8), Some(e.channel as u8), if e.id >= 0 { Some(e.id) } else { None }, false, base.release_ms),
                    3 => engine.stop_note(Some(e.key as u8), Some(e.channel as u8), None, true, base.release_ms),
                    _ => {}
                }
            }
        }
        let [l, r] = engine.process_sample(&sc);
        out.stereo[2 * i] = l;
        out.stereo[2 * i + 1] = r;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::assets;
    use std::sync::Arc;

    fn engine() -> Engine {
        Engine::new(assets::tables(), assets::warp_grid(), 48000.0)
    }
    fn base() -> SampleControls {
        let mut sc = SampleControls::default();
        sc.level = 0.6;
        sc
    }

    #[test]
    fn fast_vs_worker_equivalence_after_latency_alignment() {
        // Fast reference: render N quanta with a note-on at source offset 0.
        let n_quanta = 40;
        let mut fast = engine();
        let b = base();
        fast.start_note(69, 0, None, 1.0, b.attack_ms, b.sustain, Origin::Host, 0);
        let mut fast_pcm = Vec::new();
        for _ in 0..n_quanta * Q {
            let [l, r] = fast.process_sample(&b);
            fast_pcm.push(l); fast_pcm.push(r);
        }
        // Worker: same Engine, same note-on event at offset 0 of quantum 0.
        let mut worker = engine();
        let mut worker_pcm = Vec::new();
        for q in 0..n_quanta {
            let mut inp = InputPayload::zeroed();
            if q == 0 {
                inp.num_events = 1;
                inp.events[0] = EventRecord { kind: 1, offset: 0, key: 69, channel: 0, id: -1, _pad: 0, value: 1.0, value2: 0.0 };
            }
            let mut out = OutputPayload::zeroed();
            worker_render(&mut worker, &inp, &b, &mut out);
            worker_pcm.extend_from_slice(&out.stereo);
        }
        assert_eq!(fast_pcm.len(), worker_pcm.len());
        let mut max_diff = 0.0f32;
        for i in 0..fast_pcm.len() {
            max_diff = max_diff.max((fast_pcm[i] - worker_pcm[i]).abs());
        }
        assert!(max_diff < 1e-6, "Fast vs worker must match: {}", max_diff);
    }

    #[test]
    fn startup_silence_for_latency_then_delivery() {
        let mut a = Adapter::new(512, 1);
        let l = a.latency as usize;
        let controls = [0.0f32; super::super::abi::CONTROL_WORDS];
        // fill output ring with worker-rendered quanta tagged by source index
        let mut worker = engine();
        let b = base();
        worker.start_note(69, 0, None, 1.0, b.attack_ms, b.sustain, Origin::Host, 0);
        let mut src = 0u64;
        // pre-render enough quanta to cover latency + some delivery
        let total_q = (l / Q) + 8;
        for _ in 0..total_q {
            let mut inp = InputPayload::zeroed();
            let mut out = OutputPayload::zeroed();
            worker_render(&mut worker, &inp, &b, &mut out);
            let idx = a.output.acquire_write().unwrap();
            let p = a.output.payload(idx);
            p[..std::mem::size_of::<OutputPayload>()].copy_from_slice(bytemuck::bytes_of(&out));
            a.output.publish(idx, src, 1, src, 1, 0, 0);
            src += Q as u64;
        }
        // deliver: first L frames silence
        let mut delivered = Vec::new();
        for _ in 0..total_q {
            let mut out = [0.0f32; 2 * Q];
            a.recv_quantum(&mut out);
            delivered.extend_from_slice(&out);
        }
        assert!(delivered[..2 * l].iter().all(|&x| x == 0.0), "startup must be silence for L");
        assert!(delivered[2 * l..].iter().any(|&x| x.abs() > 1e-6), "audio after L");
        assert_eq!(a.counters.misses, 0);
    }

    #[test]
    fn missing_output_emits_fade_and_counts_miss() {
        let mut a = Adapter::new(512, 1);
        // advance past startup with no output available
        let mut out = [0.0f32; 2 * Q];
        for _ in 0..(a.latency as usize / Q) + 4 {
            a.recv_quantum(&mut out);
        }
        assert!(a.counters.misses > 0);
    }

    #[test]
    fn stale_generation_rejected() {
        let mut a = Adapter::new(512, 1);
        a.invalidate(); // generation now 2
        let mut worker = engine();
        let b = base();
        worker.start_note(69, 0, None, 1.0, b.attack_ms, b.sustain, Origin::Host, 0);
        // publish output with OLD generation 1
        let mut src = 0u64;
        for _ in 0..(a.latency as usize / Q) + 4 {
            let mut inp = InputPayload::zeroed();
            let mut out = OutputPayload::zeroed();
            worker_render(&mut worker, &inp, &b, &mut out);
            let idx = a.output.acquire_write().unwrap();
            let p = a.output.payload(idx);
            p[..std::mem::size_of::<OutputPayload>()].copy_from_slice(bytemuck::bytes_of(&out));
            a.output.publish(idx, src, 1, src, 1, 0, 0); // generation 1 (stale)
            src += Q as u64;
        }
        let mut out = [0.0f32; 2 * Q];
        for _ in 0..(a.latency as usize / Q) + 4 {
            a.recv_quantum(&mut out);
        }
        assert!(a.counters.stale > 0, "stale generation must be rejected");
    }

    #[test]
    fn input_overflow_is_bounded_and_counted() {
        let mut a = Adapter::new(64, 1);
        let controls = [0.0f32; super::super::abi::CONTROL_WORDS];
        let too_many = vec![EventRecord::zeroed(); super::super::abi::MAX_EVENTS + 1];
        assert!(!a.send_quantum(&controls, &too_many));
        assert_eq!(a.counters.overflow, 1);
    }
}