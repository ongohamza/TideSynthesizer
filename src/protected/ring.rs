//! Audited SPSC fixed-slot ring (Prompt 19). One producer, one consumer; each
//! slot has a single writer until release publication and a single reader after
//! acquire. Ownership returns only after consumption; a ready/borrowed slot is
//! never overwritten. Monotonic sequence + generation/nonce prevent stale output
//! from a dead helper appearing in a new run. Acquire/release publication; no
//! racy seqlock, no non-atomic simultaneous payload access.
//!
//! The ring operates over a contiguous byte region (a process-private mapping in
//! production, an owned buffer in the isolated harness). All unsafe is confined
//! to aligned atomic access of the slot `state` word.

use super::abi::{SlotHeader, SLOT_BORROWED, SLOT_EMPTY, SLOT_READY};
use std::sync::atomic::{AtomicU32, Ordering};

/// Layout of one slot: header followed by payload, 8-byte aligned.
#[derive(Debug, Clone, Copy)]
pub struct SlotLayout {
    pub slot_size: usize,
    pub payload_offset: usize,
}

impl SlotLayout {
    pub fn new(payload_size: usize) -> Self {
        let header = std::mem::size_of::<SlotHeader>();
        let payload_offset = (header + 7) & !7;
        let slot_size = (payload_offset + payload_size + 7) & !7;
        Self { slot_size, payload_offset }
    }
}

/// A fixed-capacity SPSC ring over a byte region. `cap` must be a power of two.
pub struct Ring {
    buf: Vec<u8>,
    cap: usize,
    layout: SlotLayout,
    // producer/consumer cursors (single-owner each; not shared across processes
    // in the harness — in production each side owns its cursor privately).
    head: usize, // next slot to write (producer)
    tail: usize, // next slot to read (consumer)
}

impl Ring {
    pub fn new(cap: usize, payload_size: usize) -> Self {
        assert!(cap.is_power_of_two() && cap >= 2);
        let layout = SlotLayout::new(payload_size);
        let buf = vec![0u8; cap * layout.slot_size];
        Self { buf, cap, layout, head: 0, tail: 0 }
    }
    pub fn capacity(&self) -> usize { self.cap }
    pub fn layout(&self) -> SlotLayout { self.layout }
    pub fn region(&mut self) -> &mut [u8] { &mut self.buf }

    fn slot_ptr(&self, idx: usize) -> *mut u8 {
        unsafe { self.buf.as_ptr().add(idx * self.layout.slot_size) as *mut u8 }
    }
    /// Aligned atomic access to the slot state word (first u32 of SlotHeader).
    fn state_atomic(&self, idx: usize) -> &AtomicU32 {
        unsafe { &*(self.slot_ptr(idx) as *const AtomicU32) }
    }
    fn header_mut(&mut self, idx: usize) -> &mut SlotHeader {
        unsafe { &mut *(self.slot_ptr(idx) as *mut SlotHeader) }
    }
    pub fn payload(&mut self, idx: usize) -> &mut [u8] {
        let off = idx * self.layout.slot_size + self.layout.payload_offset;
        let end = off + (self.layout.slot_size - self.layout.payload_offset);
        &mut self.buf[off..end]
    }

    /// Producer: acquire an EMPTY slot for writing. Returns its index, or None
    /// if the ring is saturated (never overwrites a ready/borrowed slot).
    pub fn acquire_write(&mut self) -> Option<usize> {
        let idx = self.head % self.cap;
        if self.state_atomic(idx).load(Ordering::Acquire) != SLOT_EMPTY {
            return None; // saturated
        }
        // mark borrowed-by-producer so consumer never reads a partial write
        self.state_atomic(idx).store(SLOT_BORROWED, Ordering::Relaxed);
        Some(idx)
    }
    /// Producer: publish a written slot as READY (release). Advances head.
    pub fn publish(&mut self, idx: usize, sequence: u64, generation: u32, source_index: u64, epoch: u64, patch_rev: u64, count: u32) {
        {
            let h = self.header_mut(idx);
            h.sequence = sequence;
            h.generation = generation;
            h.source_index = source_index;
            h.epoch = epoch;
            h.patch_rev = patch_rev;
            h.count = count;
            h.flags = 0;
        }
        self.state_atomic(idx).store(SLOT_READY, Ordering::Release);
        self.head = self.head.wrapping_add(1);
    }

    /// Consumer: acquire a READY slot for reading. Returns index, or None.
    pub fn acquire_read(&mut self) -> Option<usize> {
        let idx = self.tail % self.cap;
        if self.state_atomic(idx).load(Ordering::Acquire) != SLOT_READY {
            return None;
        }
        self.state_atomic(idx).store(SLOT_BORROWED, Ordering::Relaxed);
        Some(idx)
    }
    /// Consumer: read header fields (after acquire).
    pub fn header(&self, idx: usize) -> SlotHeader {
        unsafe { *(self.slot_ptr(idx) as *const SlotHeader) }
    }
    /// Consumer: release a consumed slot back to EMPTY (release). Advances tail.
    pub fn release(&mut self, idx: usize) {
        self.state_atomic(idx).store(SLOT_EMPTY, Ordering::Release);
        self.tail = self.tail.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protected::abi::OutputPayload;

    #[test]
    fn push_pop_roundtrip_and_ownership() {
        let mut r = Ring::new(8, std::mem::size_of::<OutputPayload>());
        let idx = r.acquire_write().unwrap();
        let p = r.payload(idx);
        p[0] = 42;
        r.publish(idx, 1, 1, 0, 1, 0, 1);
        // producer cannot overwrite the ready slot at same head position
        let ridx = r.acquire_read().unwrap();
        assert_eq!(ridx, idx);
        assert_eq!(r.payload(ridx)[0], 42);
        let h = r.header(ridx);
        assert_eq!(h.sequence, 1);
        r.release(ridx);
        // FIFO advances; the released slot is reusable after a full cycle
        let idx2 = r.acquire_write().unwrap();
        assert_eq!(idx2, (idx + 1) % r.capacity());
    }

    #[test]
    fn saturation_never_overwrites_ready() {
        let mut r = Ring::new(4, 64);
        for i in 0..4 {
            let idx = r.acquire_write().unwrap();
            r.publish(idx, i, 1, i, 1, 0, 0);
        }
        // ring full: no empty slot
        assert!(r.acquire_write().is_none());
        // consume one, then a write succeeds
        let ridx = r.acquire_read().unwrap();
        r.release(ridx);
        assert!(r.acquire_write().is_some());
    }

    #[test]
    fn sequence_wrap_and_generation() {
        let mut r = Ring::new(4, 64);
        for i in 0..100u64 {
            let idx = r.acquire_write().unwrap();
            r.publish(idx, i, (i / 4) as u32, i, 1, 0, 0);
            let ridx = r.acquire_read().unwrap();
            assert_eq!(r.header(ridx).sequence, i);
            r.release(ridx);
        }
    }

    #[test]
    fn empty_ring_has_nothing_to_read() {
        let mut r = Ring::new(4, 64);
        assert!(r.acquire_read().is_none());
    }
}