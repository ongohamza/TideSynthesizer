//! Versioned fixed-width shared-memory ABI (Prompt 19). Explicit repr(C), field
//! widths, alignment, little-endian, validated lengths/discriminants/finite
//! values. No pointers/Vec/String/Rust enums cross processes.

use bytemuck::{Pod, Zeroable};

pub const MAGIC: u64 = 0x5449_4445_5052_4F54; // "TIDEPROT"
pub const ABI_VERSION: u32 = 1;
pub const MAX_EVENTS: usize = 16;
pub const CONTROL_WORDS: usize = 64;

/// Region header (fixed layout, validated before any payload access).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Header {
    pub magic: u64,
    pub nonce: u64,
    pub instance_id: u64,
    pub abi_version: u32,
    pub slot_count: u32,
    pub slot_size: u32,
    pub sample_rate: u32,
    pub max_callback: u32,
    pub latency: u32,
    pub _pad0: u32,
    pub _pad1: u32,
    pub _pad2: u32,
    pub _pad3: u32,
}

/// Slot state discriminants (validated; never a Rust enum across processes).
pub const SLOT_EMPTY: u32 = 0;
pub const SLOT_READY: u32 = 1;
pub const SLOT_BORROWED: u32 = 2;

/// Fixed slot header. `state` is an aligned lock-free atomic (u32) published
/// with release/acquire; one writer until release, one reader after acquire.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SlotHeader {
    pub state: u32,
    pub generation: u32,
    pub sequence: u64,
    pub source_index: u64,
    pub epoch: u64,
    pub patch_rev: u64,
    pub count: u32,
    pub flags: u32,
}

/// Bounded tagged note/control event (source offset + identity, finite values).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct EventRecord {
    pub kind: u32, // 0=none,1=on,2=off,3=choke,4=control
    pub offset: u32,
    pub key: u32,
    pub channel: u32,
    pub id: i32,
    pub _pad: u32,
    pub value: f32,
    pub value2: f32,
}

/// Input payload: numeric controls + bounded events for one quantum.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct InputPayload {
    pub controls: [f32; CONTROL_WORDS],
    pub num_events: u32,
    pub _pad: u32,
    pub events: [EventRecord; MAX_EVENTS],
}

/// Output payload: two Q-sample stereo arrays (interleaved L,R per frame).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct OutputPayload {
    pub stereo: [f32; 2 * super::Q],
}

impl Header {
    pub fn validate(&self, expected_nonce: u64, expected_slots: u32, expected_slot_size: u32) -> Result<(), &'static str> {
        if self.magic != MAGIC { return Err("bad magic"); }
        if self.abi_version != ABI_VERSION { return Err("abi version mismatch"); }
        if self.nonce != expected_nonce { return Err("nonce mismatch"); }
        if self.slot_count != expected_slots { return Err("slot count mismatch"); }
        if self.slot_size != expected_slot_size { return Err("slot size mismatch"); }
        if self.sample_rate == 0 || self.max_callback == 0 { return Err("invalid rate/callback"); }
        if self.latency == 0 { return Err("invalid latency"); }
        Ok(())
    }
}

impl SlotHeader {
    pub fn validate_state(&self) -> Result<(), &'static str> {
        match self.state {
            SLOT_EMPTY | SLOT_READY | SLOT_BORROWED => Ok(()),
            _ => Err("invalid slot state"),
        }
    }
}

impl InputPayload {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.num_events as usize > MAX_EVENTS { return Err("event overflow"); }
        for c in self.controls.iter() {
            if !c.is_finite() { return Err("non-finite control"); }
        }
        for e in self.events[..self.num_events as usize].iter() {
            if e.kind > 4 { return Err("invalid event kind"); }
            if !e.value.is_finite() || !e.value2.is_finite() { return Err("non-finite event"); }
            if e.offset as usize >= super::Q { return Err("event offset out of quantum"); }
        }
        Ok(())
    }
}

impl OutputPayload {
    pub fn validate(&self) -> Result<(), &'static str> {
        for s in self.stereo.iter() {
            if !s.is_finite() { return Err("non-finite audio"); }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_layout_fixed_width() {
        assert_eq!(std::mem::size_of::<Header>(), 64);
        assert_eq!(std::mem::align_of::<Header>(), 8);
        assert_eq!(std::mem::size_of::<SlotHeader>(), 48);
        assert_eq!(std::mem::align_of::<SlotHeader>(), 8);
    }

    #[test]
    fn header_validation_rejects_mismatch() {
        let mut h = Header::zeroed();
        h.magic = MAGIC; h.abi_version = ABI_VERSION; h.nonce = 7;
        h.slot_count = 32; h.slot_size = 256; h.sample_rate = 48000;
        h.max_callback = 512; h.latency = 1088;
        assert!(h.validate(7, 32, 256).is_ok());
        assert!(h.validate(8, 32, 256).is_err()); // nonce
        assert!(h.validate(7, 31, 256).is_err()); // slots
        let mut bad = h; bad.magic = 0;
        assert!(bad.validate(7, 32, 256).is_err());
        let mut ver = h; ver.abi_version = 99;
        assert!(ver.validate(7, 32, 256).is_err());
    }

    #[test]
    fn input_validation_rejects_overflow_and_nonfinite() {
        let mut p = InputPayload::zeroed();
        assert!(p.validate().is_ok());
        p.num_events = MAX_EVENTS as u32 + 1;
        assert!(p.validate().is_err());
        p.num_events = 1;
        p.events[0].kind = 9;
        assert!(p.validate().is_err());
        p.events[0].kind = 1;
        p.events[0].value = f32::NAN;
        assert!(p.validate().is_err());
        p.events[0].value = 1.0;
        p.events[0].offset = super::super::Q as u32;
        assert!(p.validate().is_err());
    }

    #[test]
    fn slot_state_discriminants_validated() {
        let mut s = SlotHeader::zeroed();
        s.state = SLOT_READY; assert!(s.validate_state().is_ok());
        s.state = 7; assert!(s.validate_state().is_err());
    }

    #[test]
    fn output_validation_rejects_nonfinite() {
        let mut o = OutputPayload::zeroed();
        assert!(o.validate().is_ok());
        o.stereo[3] = f32::INFINITY;
        assert!(o.validate().is_err());
    }
}