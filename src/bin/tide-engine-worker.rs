//! tide-engine-worker — isolated Protected DSP helper (Prompt 19).
//!
//! Runs the EXACT same pure `Engine` as Fast. No iced/wgpu/CPAL/CLAP/window
//! ownership. One helper per instance. Maps an OS-private file-backed region
//! created by the supervisor, validates the versioned ABI/nonce, then serves the
//! SPSC quantum protocol: read input control/event frames, render Q samples,
//! publish completed stereo. Mutable synthesis state is private to this process.
//!
//! Usage: tide-engine-worker <region-path> <expected-nonce-hex>
//! Built only with `--features protected-worker`; never part of the CLAP lib.

use bytemuck::Zeroable;
use tide::engine::{assets, Engine, SampleControls};
use tide::protected::abi::{Header, InputPayload, OutputPayload, MAGIC, ABI_VERSION};
use tide::protected::transport::worker_render;
use tide::protected::Q;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: tide-engine-worker <region-path> <nonce-hex>");
        std::process::exit(2);
    }
    let path = &args[1];
    let nonce = u64::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap_or(0);

    let file = match std::fs::OpenOptions::new().read(true).write(true).open(path) {
        Ok(f) => f,
        Err(e) => { eprintln!("worker: open region failed: {e}"); std::process::exit(3); }
    };
    let mut map = match unsafe { memmap2::MmapMut::map_mut(&file) } {
        Ok(m) => m,
        Err(e) => { eprintln!("worker: map failed: {e}"); std::process::exit(4); }
    };
    if map.len() < std::mem::size_of::<Header>() {
        eprintln!("worker: region too small");
        std::process::exit(5);
    }
    let header: Header = *bytemuck::from_bytes(&map[..std::mem::size_of::<Header>()]);
    if header.magic != MAGIC || header.abi_version != ABI_VERSION || header.nonce != nonce {
        eprintln!("worker: handshake rejected (magic/version/nonce)");
        std::process::exit(6);
    }
    let rate = header.sample_rate;
    let cap = header.slot_count as usize;
    let slot_size = header.slot_size as usize;

    // Private per-instance Engine using shared immutable assets (read-only bank).
    let mut engine = Engine::new(assets::tables(), assets::warp_grid(), rate as f32);
    let mut base = SampleControls::neutral();
    base.level = 0.6;

    // Ring cursors are private to this worker (consumer of input, producer of output).
    let header_size = std::mem::size_of::<Header>();
    let input_base = header_size;
    let output_base = header_size + cap * slot_size;
    let mut in_tail = 0usize;
    let mut out_head = 0usize;
    let mut delivered_source = 0u64;

    loop {
        // acquire a READY input slot
        let in_idx = in_tail % cap;
        let in_off = input_base + in_idx * slot_size;
        let state = unsafe { &*(map.as_ptr().add(in_off) as *const std::sync::atomic::AtomicU32) };
        if state.load(std::sync::atomic::Ordering::Acquire) != tide::protected::abi::SLOT_READY {
            std::thread::yield_now();
            continue;
        }
        state.store(tide::protected::abi::SLOT_BORROWED, std::sync::atomic::Ordering::Relaxed);
        let payload_off = in_off + ((std::mem::size_of::<tide::protected::abi::SlotHeader>() + 7) & !7);
        let inp: InputPayload = *bytemuck::from_bytes(&map[payload_off..payload_off + std::mem::size_of::<InputPayload>()]);
        let h: tide::protected::abi::SlotHeader = *bytemuck::from_bytes(&map[in_off..in_off + std::mem::size_of::<tide::protected::abi::SlotHeader>()]);
        if inp.validate().is_err() {
            state.store(tide::protected::abi::SLOT_EMPTY, std::sync::atomic::Ordering::Release);
            in_tail = in_tail.wrapping_add(1);
            continue;
        }
        // render quantum with the same Engine
        let mut out = OutputPayload::zeroed();
        worker_render(&mut engine, &inp, &base, &mut out);
        // release input
        state.store(tide::protected::abi::SLOT_EMPTY, std::sync::atomic::Ordering::Release);
        in_tail = in_tail.wrapping_add(1);

        // publish output slot
        let out_idx = out_head % cap;
        let out_off = output_base + out_idx * slot_size;
        let ostate = unsafe { &*(map.as_ptr().add(out_off) as *const std::sync::atomic::AtomicU32) };
        if ostate.load(std::sync::atomic::Ordering::Acquire) != tide::protected::abi::SLOT_EMPTY {
            // output ring saturated: drop is bounded; supervisor observes misses
            continue;
        }
        ostate.store(tide::protected::abi::SLOT_BORROWED, std::sync::atomic::Ordering::Relaxed);
        let opayload_off = out_off + ((std::mem::size_of::<tide::protected::abi::SlotHeader>() + 7) & !7);
        map[opayload_off..opayload_off + std::mem::size_of::<OutputPayload>()].copy_from_slice(bytemuck::bytes_of(&out));
        let oh = tide::protected::abi::SlotHeader {
            state: tide::protected::abi::SLOT_READY,
            generation: h.generation,
            sequence: h.sequence,
            source_index: h.source_index,
            epoch: h.epoch,
            patch_rev: h.patch_rev,
            count: 0,
            flags: 0,
        };
        map[out_off..out_off + std::mem::size_of::<tide::protected::abi::SlotHeader>()].copy_from_slice(bytemuck::bytes_of(&oh));
        ostate.store(tide::protected::abi::SLOT_READY, std::sync::atomic::Ordering::Release);
        out_head = out_head.wrapping_add(1);
        delivered_source = delivered_source.wrapping_add(Q as u64);
        let _ = delivered_source;
    }
}