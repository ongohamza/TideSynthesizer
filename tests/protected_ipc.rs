//! Cross-process Protected IPC integration test (Prompt 19).
//! Run: cargo test --features protected-worker --test protected_ipc
//! Spawns the real tide-engine-worker helper over an OS-private mapping and
//! verifies handshake, bounded quantum delivery, and version-mismatch rejection.

use bytemuck::Zeroable;
use std::sync::atomic::{AtomicU32, Ordering};
use tide::protected::abi::{
    EventRecord, Header, InputPayload, OutputPayload, SlotHeader, MAGIC, ABI_VERSION,
    SLOT_EMPTY, SLOT_READY, SLOT_BORROWED,
};
use tide::protected::supervisor::Region;
use tide::protected::Q;

fn slot_offsets(r: &Region) -> (usize, usize, usize) {
    let header_size = std::mem::size_of::<Header>();
    let payload_off = (std::mem::size_of::<SlotHeader>() + 7) & !7;
    (header_size, header_size + r.slot_count as usize * r.slot_size as usize, payload_off)
}

#[test]
fn worker_handshake_and_quantum_delivery() {
    let nonce = 0x1234_5678_9abc_def0u64;
    let mut r = Region::create(48000, 512, 1, nonce).unwrap();
    let bin = env!("CARGO_BIN_EXE_tide-engine-worker");
    let mut child = std::process::Command::new(bin)
        .arg(r.path.to_str().unwrap())
        .arg(format!("{:#x}", nonce))
        .spawn()
        .expect("spawn worker");

    let (in_base, out_base, payload_off) = slot_offsets(&r);
    let cap = r.slot_count as usize;
    let ss = r.slot_size as usize;

    // Producer: write a note-on input quantum at source index 0.
    let mut inp = InputPayload::zeroed();
    inp.num_events = 1;
    inp.events[0] = EventRecord { kind: 1, offset: 0, key: 69, channel: 0, id: -1, _pad: 0, value: 1.0, value2: 0.0 };
    let in_off = in_base;
    let h = SlotHeader { state: SLOT_READY, generation: 1, sequence: 1, source_index: 0, epoch: 1, patch_rev: 0, count: 1, flags: 0 };
    r.map[in_off..in_off + std::mem::size_of::<SlotHeader>()].copy_from_slice(bytemuck::bytes_of(&h));
    r.map[in_off + payload_off..in_off + payload_off + std::mem::size_of::<InputPayload>()].copy_from_slice(bytemuck::bytes_of(&inp));
    let state = unsafe { &*(r.map.as_ptr().add(in_off) as *const AtomicU32) };
    state.store(SLOT_READY, Ordering::Release);

    // Consumer: wait (bounded, off-RT test only) for output slot 0 ready.
    let out_off = out_base;
    let ostate = unsafe { &*(r.map.as_ptr().add(out_off) as *const AtomicU32) };
    let mut ready = false;
    for _ in 0..2000 {
        if ostate.load(Ordering::Acquire) == SLOT_READY { ready = true; break; }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(ready, "worker must publish output quantum");
    ostate.store(SLOT_BORROWED, Ordering::Relaxed);
    let o: OutputPayload = *bytemuck::from_bytes(&r.map[out_off + payload_off..out_off + payload_off + std::mem::size_of::<OutputPayload>()]);
    assert!(o.validate().is_ok());
    let energy: f32 = o.stereo.iter().map(|x| x * x).sum();
    assert!(energy > 1e-6, "worker must render audible note: {}", energy);
    ostate.store(SLOT_EMPTY, Ordering::Release);

    let _ = child.kill();
    let _ = child.wait();
    let _ = cap; let _ = ss;
}

#[test]
fn worker_rejects_nonce_mismatch() {
    let nonce = 0xaaaau64;
    let r = Region::create(48000, 512, 1, nonce).unwrap();
    let bin = env!("CARGO_BIN_EXE_tide-engine-worker");
    let out = std::process::Command::new(bin)
        .arg(r.path.to_str().unwrap())
        .arg(format!("{:#x}", nonce.wrapping_add(1))) // wrong nonce
        .output()
        .expect("spawn worker");
    assert!(!out.status.success(), "worker must reject nonce mismatch");
    assert_eq!(out.status.code(), Some(6));
}

#[test]
fn worker_rejects_bad_magic() {
    let nonce = 0xbbbbu64;
    let mut r = Region::create(48000, 512, 1, nonce).unwrap();
    // corrupt magic
    let mut h = r.header();
    h.magic = 0;
    r.map[..std::mem::size_of::<Header>()].copy_from_slice(bytemuck::bytes_of(&h));
    let bin = env!("CARGO_BIN_EXE_tide-engine-worker");
    let out = std::process::Command::new(bin)
        .arg(r.path.to_str().unwrap())
        .arg(format!("{:#x}", nonce))
        .output()
        .expect("spawn worker");
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(6));
    let _ = ABI_VERSION; let _ = MAGIC; let _ = Q;
}