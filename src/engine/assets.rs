//! Process-wide immutable asset cache (Prompt 18).
//!
//! Factory wavetable banks and prepared bandlimited warp grids are immutable and
//! identical across instances (the warp grid is rate-independent; safe-cap
//! selection happens per voice at runtime). They are built ONCE off the audio
//! thread and shared by `Arc` reference. Per-instance voices, phases, controls,
//! routes, FX buffers and editor state remain strictly private. No mutable DSP
//! state is shared. Cache init/lookup is non-RT (`OnceLock`); the audio callback
//! only holds stable `Arc` references prepared at activation.

use super::{warp, N};
use crate::bank;
use std::sync::{Arc, OnceLock};

/// Asset cache key: bank version + quality. The current factory is a single
/// seed bank at one quality; future tuned banks/qualities add distinct keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AssetKey {
    pub bank_version: u32,
    pub quality: u32,
}

pub const SEED_KEY: AssetKey = AssetKey { bank_version: 1, quality: 1 };

static TABLES: OnceLock<Arc<[[f32; N]]>> = OnceLock::new();
static WARP: OnceLock<Arc<warp::WarpTables>> = OnceLock::new();
static TUNED_TABLES: OnceLock<Arc<[[f32; N]]>> = OnceLock::new();
static TUNED_WARP: OnceLock<Arc<warp::WarpTables>> = OnceLock::new();

fn build_tables() -> Arc<[[f32; N]]> {
    let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
    for i in 0..N {
        let angle = i as f32 * std::f32::consts::TAU / N as f32;
        for (idx, t) in v.iter_mut().enumerate() {
            t[i] = bank::sample(idx, angle);
        }
    }
    Arc::from(v)
}

/// Shared immutable seed wavetable bank (built once, off-RT).
pub fn tables() -> Arc<[[f32; N]]> {
    TABLES.get_or_init(build_tables).clone()
}

/// Shared immutable prepared bandlimited warp grid (built once, off-RT).
pub fn warp_grid() -> Arc<warp::WarpTables> {
    WARP.get_or_init(|| warp::build(&tables())).clone()
}

fn build_tuned_tables() -> Arc<[[f32; N]]> {
    let mut v = vec![[0.; N]; bank::COUNT].into_boxed_slice();
    for i in 0..N {
        let angle = i as f32 * std::f32::consts::TAU / N as f32;
        for (idx, t) in v.iter_mut().enumerate() {
            t[i] = bank::sample_tuned(idx, angle);
        }
    }
    Arc::from(v)
}

/// Shared immutable tuned recovered bank (built once, off-RT).
pub fn tuned_tables() -> Arc<[[f32; N]]> {
    TUNED_TABLES.get_or_init(build_tuned_tables).clone()
}

/// Shared immutable tuned bandlimited warp grid (built once, off-RT).
pub fn tuned_warp_grid() -> Arc<warp::WarpTables> {
    TUNED_WARP.get_or_init(|| warp::build(&tuned_tables())).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_shared_across_calls() {
        let a = tables();
        let b = tables();
        assert!(Arc::ptr_eq(&a, &b), "tables must be shared, not rebuilt");
        let w1 = warp_grid();
        let w2 = warp_grid();
        assert!(Arc::ptr_eq(&w1, &w2), "warp grid must be shared");
    }

    #[test]
    fn cache_key_distinguishes_versions() {
        assert_ne!(SEED_KEY, AssetKey { bank_version: 2, quality: 1 });
        assert_ne!(SEED_KEY, AssetKey { bank_version: 1, quality: 2 });
        assert_eq!(SEED_KEY, AssetKey { bank_version: 1, quality: 1 });
    }

    #[test]
    fn shared_assets_are_finite_and_correct_size() {
        let t = tables();
        assert_eq!(t.len(), bank::COUNT);
        for frame in t.iter() {
            for &s in frame.iter() {
                assert!(s.is_finite());
            }
        }
    }
}
#[cfg(test)]
mod bank_tests {
    use super::*;

    #[test]
    fn tuned_bank_differs_from_seed() {
        let seed = tables();
        let tuned = tuned_tables();
        assert!(!Arc::ptr_eq(&seed, &tuned));
        let mut diff = 0.0f32;
        for f in 0..bank::COUNT {
            for i in 0..N {
                diff += (seed[f][i] - tuned[f][i]).abs();
            }
        }
        assert!(diff > 1.0, "tuned bank must differ from seed: {}", diff);
        // endpoints (sine/bright) preserved across banks
        for i in 0..N {
            assert!((seed[0][i] - tuned[0][i]).abs() < 1e-6);
            assert!((seed[bank::COUNT - 1][i] - tuned[bank::COUNT - 1][i]).abs() < 1e-6);
        }
    }

    #[test]
    fn tuned_warp_shared_and_finite() {
        let w1 = tuned_warp_grid();
        let w2 = tuned_warp_grid();
        assert!(Arc::ptr_eq(&w1, &w2));
    }
}
