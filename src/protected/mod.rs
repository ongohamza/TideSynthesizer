//! Protected DSP helper transport (Prompt 19). Crash containment, NOT a memory
//! reduction. Production stays Fast until Prompt 20. The same pure `Engine` runs
//! in the helper; this module defines the versioned fixed-width shared-memory
//! ABI, an audited SPSC fixed-slot ring, the bounded source-time adapter, and the
//! non-RT supervisor. No GUI/CLAP/CPAL handles cross the boundary; no pointers,
//! Vec, String or Rust enums with invalid discriminants cross processes.
//!
//! All unsafe layout/atomic code is isolated here with layout + ownership tests.

pub mod abi;
pub mod mode;
pub mod ring;
pub mod supervisor;
pub mod transport;

/// Render quantum (frames). Fixed throughout activation.
pub const Q: usize = 64;

/// Pipeline latency L = Q * ceil((2*M + Q)/Q) for negotiated max callback M.
/// Fixed throughout activation; reported in addition to intrinsic DSP latency D.
pub fn pipeline_latency(max_callback: u32) -> u32 {
    let m = max_callback as u64;
    let q = Q as u64;
    let l = q * ((2 * m + q + q - 1) / q);
    l as u32
}

/// Ring capacity (slots, power of two) >= ceil((L+M)/Q) + 4.
pub fn ring_capacity(max_callback: u32) -> usize {
    let l = pipeline_latency(max_callback) as u64;
    let m = max_callback as u64;
    let q = Q as u64;
    let need = ((l + m + q - 1) / q) + 4;
    let mut cap = 1usize;
    while (cap as u64) < need {
        cap <<= 1;
    }
    cap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_formula_matches_spec() {
        // 48kHz M=512 -> L = 64*ceil((1024+64)/64) = 64*17 = 1088
        assert_eq!(pipeline_latency(512), 1088);
        assert_eq!(pipeline_latency(256), 64 * ((512 + 64 + 63) / 64) as u32);
        assert_eq!(pipeline_latency(64), 64 * ((128 + 64 + 63) / 64) as u32);
    }

    #[test]
    fn capacity_is_power_of_two_and_bounded() {
        for m in [1u32, 64, 256, 512, 1024, 2048] {
            let c = ring_capacity(m);
            assert!(c.is_power_of_two());
            let l = pipeline_latency(m) as u64;
            assert!(c as u64 >= (l + m as u64 + Q as u64 - 1) / Q as u64 + 4);
        }
    }

    #[test]
    fn no_integer_overflow_at_max_m() {
        let _ = pipeline_latency(8192);
        let _ = ring_capacity(8192);
    }
}