//! Multi-bank wavetable oscillator source (Prompt: richer wave shapes).
//!
//! Banks = procedural classic shapes + imported wavetables (compacted to <=8
//! frames of 2048 at build time from installed Arturia Pigments / MiniFreak
//! libraries; Serum-compatible .wav/.raw import supported). Each bank carries a
//! prepared bandlimited warp grid. Built once OFF-RT; audio holds Arc refs.

use super::warp::{self, WarpTables};
use super::N;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Mutex;

#[derive(Clone)]
pub struct Bank {
    pub name: Arc<str>,
    pub frames: Arc<[[f32; N]]>,
    pub warp: Arc<WarpTables>,
    pub mipmaps: Arc<super::mipmap::Mipmaps>,
}

/// RT-safe appendable bank registry. The current bank list is published via an
/// atomic pointer; readers `load()` clone the Arc (never the last ref — every
/// published list is retained). `append()` (off-RT) clones the current list,
/// extends it, and publishes; old lists stay alive for in-flight RT readers.
/// Legacy u8 indices are a stable prefix; Serum banks append after them.
pub struct BankRegistry {
    ptr: AtomicPtr<Vec<Bank>>,
    retain: Mutex<Vec<Arc<Vec<Bank>>>>,
}

impl BankRegistry {
    pub fn new(banks: Arc<Vec<Bank>>) -> Self {
        let ptr = Arc::as_ptr(&banks) as *mut Vec<Bank>;
        Self { ptr: AtomicPtr::new(ptr), retain: Mutex::new(vec![banks]) }
    }

    /// RT read: clone the current bank-list Arc (atomic increment; the retained
    /// list keeps a reference so the drop never deallocates on the RT thread).
    pub fn load(&self) -> Arc<Vec<Bank>> {
        let p = self.ptr.load(Ordering::Acquire);
        // SAFETY: `p` is a published list retained in `retain` for the lifetime
        // of `self` (retain-all; never freed while self lives). Mirrors Arc::clone.
        unsafe {
            Arc::increment_strong_count(p);
            Arc::from_raw(p)
        }
    }

    /// Off-RT: append banks and publish a new list (legacy prefix preserved).
    /// Holds the lock across read-clone-extend-publish (no lost update under
    /// concurrent multi-instance loads) and dedupes by name so cycling the same
    /// tables does not grow the registry. Retention is bounded by the number of
    /// UNIQUE tables loaded (≈217 factory); each carries mipmaps (~9 caps ×
    /// frames × 8 KiB) — worst case ~1.5 GiB if the whole library is cycled.
    /// TODO(P10): epoch-grace eviction / fewer mipmap caps for runtime tables.
    pub fn append(&self, extra: Vec<Bank>) {
        let mut g = self.retain.lock().unwrap();
        let cur = g.last().cloned().unwrap_or_else(|| Arc::new(Vec::new()));
        let mut v = (*cur).clone();
        for b in extra {
            if !v.iter().any(|x| x.name == b.name) {
                v.push(b);
            }
        }
        let arc = Arc::new(v);
        let p = Arc::as_ptr(&arc) as *mut Vec<Bank>;
        g.push(arc);
        self.ptr.store(p, Ordering::Release);
    }

    /// Off-RT name lookup (index into the current list).
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.load().iter().position(|b| b.name.as_ref() == name)
    }

    pub fn len(&self) -> usize {
        self.load().len()
    }
}

impl Bank {
    /// Build a runtime bank from a loaded wavetable (off-RT). Reuses the shared
    /// seed warp grid (the per-bank warp grid is unused by DSP; mipmaps carry the
    /// bandlimiting) to avoid a costly per-table grid build.
    pub fn from_wt(name: Arc<str>, wt: &super::content::WtTable) -> Bank {
        // Sanitize non-finite samples (a corrupt user wav must not NaN the engine).
        let mut frames = wt.frames.clone();
        for f in frames.iter_mut() {
            for s in f.iter_mut() {
                if !s.is_finite() { *s = 0.0; }
            }
        }
        let frames: Arc<[[f32; N]]> = Arc::from(frames.into_boxed_slice());
        let mipmaps = super::mipmap::Mipmaps::build(&frames);
        Bank { name, frames, warp: super::assets::warp_grid(), mipmaps }
    }
}

static SHARED_BANKS: OnceLock<Arc<BankRegistry>> = OnceLock::new();

/// Process-wide shared bank registry (legacy banks + runtime Serum tables).
/// Engines read it; the GUI/state writer appends Serum tables off-RT.
pub fn shared_banks() -> Arc<BankRegistry> {
    SHARED_BANKS.get_or_init(|| Arc::new(BankRegistry::new(registry()))).clone()
}

/// Procedural single-cycle shapes.
fn procedural(kind: u8) -> [f32; N] {
    let mut t = [0.0f32; N];
    for i in 0..N {
        let p = i as f32 / N as f32;
        t[i] = match kind {
            0 => (2.0 * std::f32::consts::PI * p).sin(),           // sine
            1 => 2.0 * p - 1.0,                                     // saw
            2 => if p < 0.5 { 1.0 } else { -1.0 },                  // square
            3 => 1.0 - 4.0 * (p - 0.5).abs(),                       // triangle
            4 => if p < 0.25 { 1.0 } else { -1.0 },                 // pulse 25
            _ => {
                // supersaw: 7 detuned saws
                let mut s = 0.0;
                for k in 0..7 {
                    let det = (k as f32 - 3.0) * 0.0035;
                    let q = (p * (1.0 + det)).fract();
                    s += 2.0 * q - 1.0;
                }
                s / 7.0
            }
        };
    }
    t
}

fn frames_from_raw(bytes: &[u8]) -> Vec<[f32; N]> {
    let mut out = Vec::new();
    let mut off = 0;
    while off + N * 4 <= bytes.len() {
        let mut f = [0.0f32; N];
        for i in 0..N {
            f[i] = f32::from_le_bytes([
                bytes[off + i * 4],
                bytes[off + i * 4 + 1],
                bytes[off + i * 4 + 2],
                bytes[off + i * 4 + 3],
            ]);
        }
        for x in f.iter_mut() { if !x.is_finite() { *x = 0.0; } }
        out.push(f);
        off += N * 4;
    }
    if out.is_empty() {
        out.push(procedural(0));
    }
    out
}

macro_rules! imported {
    ($name:expr, $path:expr) => {{
        let frames: Arc<[[f32; N]]> = Arc::from(frames_from_raw(include_bytes!($path)).into_boxed_slice());
        let w = warp::build(&frames);
        let mipmaps = super::mipmap::Mipmaps::build(&frames);
        Bank { name: Arc::from($name), frames, warp: w, mipmaps }
    }};
}

static REGISTRY: OnceLock<Arc<Vec<Bank>>> = OnceLock::new();

/// All banks (procedural + imported). Built once, off-RT.
pub fn registry() -> Arc<Vec<Bank>> {
    REGISTRY
        .get_or_init(|| {
            let mut v: Vec<Bank> = Vec::new();
            // index 0 = original seed morph bank (neutral compatibility)
            let seed_frames = super::assets::tables();
            let seed_mips = super::mipmap::Mipmaps::build(&seed_frames);
            v.push(Bank { name: Arc::from("Tide Original"), frames: seed_frames, warp: super::assets::warp_grid(), mipmaps: seed_mips });
            for (kind, name) in [
                (0u8, "Sine"),
                (1, "Saw"),
                (2, "Square"),
                (3, "Triangle"),
                (4, "Pulse 25"),
                (5, "Supersaw"),
            ] {
                let frames: Arc<[[f32; N]]> = Arc::from(vec![procedural(kind)].into_boxed_slice());
                let w = warp::build(&frames);
                let mipmaps = super::mipmap::Mipmaps::build(&frames);
                v.push(Bank { name: Arc::from(name), frames, warp: w, mipmaps });
            }
            v.push(imported!("Basic Waves", "../../assets/wavetables/pig_basic_waves.raw"));
            v.push(imported!("Rounded Saw", "../../assets/wavetables/pig_rounded_saw.raw"));
            v.push(imported!("Rounded Square", "../../assets/wavetables/pig_rounded_square.raw"));
            v.push(imported!("Sin Saw", "../../assets/wavetables/pig_sin_saw.raw"));
            v.push(imported!("Sin Tri Saw", "../../assets/wavetables/pig_sin_tri_saw.raw"));
            v.push(imported!("Square PWM", "../../assets/wavetables/pig_square_pwm.raw"));
            v.push(imported!("3OSC", "../../assets/wavetables/pig_3osc.raw"));
            v.push(imported!("Ultrasaw", "../../assets/wavetables/pig_ultrasaw.raw"));
            v.push(imported!("MB2 Shapes", "../../assets/wavetables/pig_shapes.raw"));
            Arc::new(v)
        })
        .clone()
}

/// Frame blend indices + fraction for a position within a bank.
pub fn frame_blend(frames: &[[f32; N]], pos: f32) -> (usize, usize, f32) {
    let n = frames.len();
    if n <= 1 {
        return (0, 0, 0.0);
    }
    let x = pos.clamp(0.0, 1.0) * (n - 1) as f32;
    let l = x as usize;
    (l, (l + 1).min(n - 1), x.fract())
}

/// Import a Serum-compatible float32/16-bit .wav or raw float32 wavetable into
/// frames (off-RT). Returns None on unreadable/empty input.
pub fn import_bytes(bytes: &[u8]) -> Option<Vec<[f32; N]>> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        // parse fmt + data
        let mut i = 12usize;
        let mut fmt: Option<(u16, u16)> = None;
        let mut data: Option<&[u8]> = None;
        while i + 8 <= bytes.len() {
            let cid = &bytes[i..i + 4];
            let sz = u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
            let body = &bytes[i + 8..(i + 8 + sz).min(bytes.len())];
            if cid == b"fmt " && body.len() >= 16 {
                fmt = Some((
                    u16::from_le_bytes([body[0], body[1]]),
                    u16::from_le_bytes([body[14], body[15]]),
                ));
            }
            if cid == b"data" {
                data = Some(body);
            }
            i += 8 + sz + (sz & 1);
        }
        let (af, bits) = fmt?;
        let d = data?;
        let samples: Vec<f32> = if af == 3 && bits == 32 {
            d.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        } else if af == 1 && bits == 16 {
            d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
        } else {
            return None;
        };
        let fs = if samples.len() % N == 0 { N } else { 1536 };
        let mut fr: Vec<[f32; N]> = Vec::new();
        let cnt = samples.len() / fs;
        for j in 0..cnt.max(1) {
            let slice = &samples[(j * fs).min(samples.len())..((j + 1) * fs).min(samples.len())];
            if slice.is_empty() {
                break;
            }
            let mut f = [0.0f32; N];
            for k in 0..N {
                let x = k as f32 * (slice.len() - 1) as f32 / (N - 1) as f32;
                let i0 = x as usize;
                let fr0 = x - i0 as f32;
                f[k] = slice[i0] * (1.0 - fr0) + slice[(i0 + 1).min(slice.len() - 1)] * fr0;
            }
            fr.push(f);
        }
        if fr.is_empty() {
            return None;
        }
        // cap to 8 frames
        if fr.len() > 8 {
            fr = (0..8).map(|k| fr[round_idx(k, fr.len())]).collect();
        }
        Some(fr)
    } else {
        let fr = frames_from_raw(bytes);
        if fr.is_empty() {
            None
        } else {
            Some(fr)
        }
    }
}

fn round_idx(k: usize, len: usize) -> usize {
    ((k as f32 * (len - 1) as f32 / 7.0).round() as usize).min(len - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_procedural_and_imported() {
        let r = registry();
        assert!(r.len() >= 16);
        assert_eq!(r[0].name.as_ref(), "Tide Original");
        assert_eq!(r[1].name.as_ref(), "Sine");
        assert_eq!(r[2].name.as_ref(), "Saw");
        assert!(r.iter().any(|b| b.name.as_ref() == "Basic Waves"));
        for b in r.iter() {
            assert!(!b.frames.is_empty());
            for f in b.frames.iter() {
                for &s in f.iter() {
                    assert!(s.is_finite());
                }
            }
        }
    }

    #[test]
    fn procedural_shapes_distinct() {
        let s = procedural(0);
        let saw = procedural(1);
        let sq = procedural(2);
        let mut d = 0.0;
        for i in 0..N {
            d += (s[i] - saw[i]).abs() + (saw[i] - sq[i]).abs();
        }
        assert!(d > 100.0);
    }

    #[test]
    fn import_wav_roundtrip() {
        // build a tiny float32 wav (2 frames) and import
        let mut bytes = Vec::new();
        let frames = 2;
        let data_len = frames * N * 4;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&3u16.to_le_bytes()); // float
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&44100u32.to_le_bytes());
        bytes.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        bytes.extend_from_slice(&4u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data_len as u32).to_le_bytes());
        for f in 0..frames {
            for i in 0..N {
                let v = ((i as f32 / N as f32) * 2.0 - 1.0) * (f as f32 + 1.0) * 0.5;
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let fr = import_bytes(&bytes).unwrap();
        assert_eq!(fr.len(), 2);
    }

    #[test]
    fn frame_blend_bounds() {
        let r = registry();
        let b = &r[6];
        let (l, rr, f) = frame_blend(&b.frames, 1.0);
        assert!(l < b.frames.len() && rr < b.frames.len() && f <= 1.0);
        let (l0, _, f0) = frame_blend(&b.frames, 0.0);
        assert_eq!(l0, 0);
        assert!(f0 < 1e-6);
    }
}
#[cfg(test)]
mod bank_render_tests {
    use super::*;
    use crate::engine::{Engine, Origin, SampleControls};

    #[test]
    fn bank_selection_changes_waveform() {
        let reg = registry();
        let sine_idx = reg.iter().position(|b| b.name.as_ref() == "Sine").unwrap() as u8;
        let saw_idx = reg.iter().position(|b| b.name.as_ref() == "Saw").unwrap() as u8;
        let mut e0 = Engine::with_banks(reg.clone(), 48000.0);
        let mut e1 = Engine::with_banks(reg, 48000.0);
        let mut s = SampleControls::neutral();
        s.level = 1.0;
        s.a_bank = sine_idx;
        let mut s1 = s.clone();
        s1.a_bank = saw_idx;
        e0.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        e1.start_note(69, 0, None, 1.0, 5., 1., Origin::Host, 0);
        let mut diff = 0.0f32;
        for _ in 0..4000 {
            diff += (e0.process_sample(&s)[0] - e1.process_sample(&s1)[0]).abs();
        }
        assert!(diff > 10.0, "sine vs saw bank must differ: {}", diff);
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;

    fn test_bank(name: &'static str) -> Bank {
        let frames: Arc<[[f32; N]]> = Arc::from(vec![procedural(1)].into_boxed_slice());
        let warp = warp::build(&frames);
        let mipmaps = crate::engine::mipmap::Mipmaps::build(&frames);
        Bank { name: Arc::from(name), frames, warp, mipmaps }
    }

    #[test]
    fn runtime_bank_append_and_lookup() {
        let reg = BankRegistry::new(registry());
        let n0 = reg.len();
        assert!(reg.index_of("Sine").is_some());
        reg.append(vec![test_bank("Serum Test")]);
        assert_eq!(reg.len(), n0 + 1);
        assert_eq!(reg.index_of("Serum Test"), Some(n0));
    }

    #[test]
    fn legacy_indices_stable_after_append() {
        let reg = BankRegistry::new(registry());
        let sine = reg.index_of("Sine").unwrap();
        reg.append(vec![test_bank("Extra")]);
        assert_eq!(reg.index_of("Sine"), Some(sine));
    }

    #[test]
    fn bank_load_rt_no_heap_under_append() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let reg = Arc::new(BankRegistry::new(registry()));
        let r2 = reg.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let writer = std::thread::spawn(move || {
            for _ in 0..60 {
                if s2.load(Ordering::Relaxed) { break; }
                r2.append(vec![test_bank("Runtime")]);
                std::thread::yield_now();
            }
        });
        crate::rt_guard::arm();
        for _ in 0..20000 { let _ = reg.load(); }
        let n = crate::rt_guard::disarm_and_count();
        stop.store(true, Ordering::Relaxed);
        writer.join().unwrap();
        assert_eq!(n, 0, "bank load performed {n} heap ops on RT");
    }
}
