//! Runtime content registry (Serum-2 parity P2b).
//!
//! Resolves Serum relative content paths (wavetables, samples, SFZ instruments,
//! convolution IRs) against a configured Serum content root, case-insensitively
//! and at any directory depth (SFZ refs are relative to their own pack dir).
//! All IO and cache access is OFF-RT; the audio path never touches this module
//! in P2b (P3 wires wavetable consumption). Missing content yields
//! [`ContentError::Missing`] so the caller can badge + fall back, never hang.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::serum::paths::normalize_rel_path;

pub const WT_FRAME: usize = 2048;
/// Hard bound on wavetable frames (guards malformed/hostile files).
pub const MAX_WT_FRAMES: usize = 4096;
/// Hard bound on decoded sample frames per channel (guards OOM).
pub const MAX_SAMPLE_FRAMES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentError {
    Missing(String),
    Io(String),
    Format(String),
}

impl std::fmt::Display for ContentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContentError::Missing(p) => write!(f, "missing content: {p}"),
            ContentError::Io(e) => write!(f, "content io: {e}"),
            ContentError::Format(e) => write!(f, "content format: {e}"),
        }
    }
}
impl std::error::Error for ContentError {}

/// A loaded wavetable: full-depth frames of 2048 f32 samples.
#[derive(Debug, Clone)]
pub struct WtTable {
    pub name: String,
    pub frames: Vec<[f32; WT_FRAME]>,
}

/// Decoded audio (samples/IRs): interleaved f32 in [-1, 1].
#[derive(Debug, Clone)]
pub struct SampleData {
    pub sample_rate: u32,
    pub channels: u8,
    pub samples: Vec<f32>,
}

/// One SFZ region (key/velocity zone → sample).
#[derive(Debug, Clone, PartialEq)]
pub struct SfzRegion {
    pub lokey: u8,
    pub hikey: u8,
    pub pitch_keycenter: u8,
    pub lovel: u8,
    pub hivel: u8,
    pub sample: String,
}

#[derive(Debug, Clone, Default)]
pub struct SfzInstrument {
    pub regions: Vec<SfzRegion>,
}

/// Per-area file index: lowercased relative path → full path, plus a basename
/// map for fast suffix matching. Built off-RT by walking the area directory.
struct AreaIndex {
    files: Vec<(String, PathBuf)>,
    exact: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
}

impl AreaIndex {
    fn build(root: &Path) -> Self {
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(rel) = p.strip_prefix(root) {
                    let rel = rel.to_string_lossy().replace('\\', "/").to_lowercase();
                    files.push((rel, p));
                }
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut exact = HashMap::new();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, (rel, _)) in files.iter().enumerate() {
            exact.entry(rel.clone()).or_insert(i);
            if let Some(name) = rel.rsplit('/').next() {
                by_name.entry(name.to_string()).or_default().push(i);
            }
        }
        Self { files, exact, by_name }
    }

    /// Resolve a normalized lowercase query: exact relpath, else suffix match
    /// in either direction (partial pack-relative ref, or cross-area `../` tail).
    fn find(&self, q: &str) -> Option<PathBuf> {
        if let Some(&i) = self.exact.get(q) {
            return Some(self.files[i].1.clone());
        }
        let name = q.rsplit('/').next()?;
        let candidates = self.by_name.get(name)?;
        for &i in candidates {
            let rel = &self.files[i].0;
            if rel == q
                || rel.ends_with(&format!("/{q}"))
                || q.ends_with(&format!("/{rel}"))
            {
                return Some(self.files[i].1.clone());
            }
        }
        None
    }
}

struct PathIndex {
    tables: AreaIndex,
    samples: AreaIndex,
    multisamples: AreaIndex,
    impulses: AreaIndex,
}

impl PathIndex {
    fn build(root: &Path) -> Self {
        Self {
            tables: AreaIndex::build(&root.join("Tables")),
            samples: AreaIndex::build(&root.join("Samples")),
            multisamples: AreaIndex::build(&root.join("Multisamples")),
            impulses: AreaIndex::build(&root.join("Impulses")),
        }
    }
}

fn strip_leading_parents(s: &str) -> String {
    let mut t = s;
    while let Some(rest) = t.strip_prefix("../") {
        t = rest;
    }
    t.to_string()
}

/// Runtime content registry. Off-RT only.
pub struct ContentRegistry {
    root: PathBuf,
    index: OnceLock<PathIndex>,
    wt_cache: Mutex<Cache<Arc<WtTable>>>,
    sample_cache: Mutex<Cache<Arc<SampleData>>>,
    sfz_cache: Mutex<Cache<Arc<SfzInstrument>>>,
}

/// Bounded insertion-order cache (FIFO eviction). Off-RT (Mutex) only.
struct Cache<V> {
    map: HashMap<String, V>,
    order: std::collections::VecDeque<String>,
    cap: usize,
}
impl<V: Clone> Cache<V> {
    fn new(cap: usize) -> Self {
        Self { map: HashMap::new(), order: std::collections::VecDeque::new(), cap }
    }
    fn get(&self, k: &str) -> Option<V> {
        self.map.get(k).cloned()
    }
    fn insert(&mut self, k: String, v: V) {
        if self.map.contains_key(&k) {
            return;
        }
        while self.map.len() >= self.cap {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            } else {
                break;
            }
        }
        self.order.push_back(k.clone());
        self.map.insert(k, v);
    }
    fn len(&self) -> usize {
        self.map.len()
    }
}

impl ContentRegistry {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            index: OnceLock::new(),
            wt_cache: Mutex::new(Cache::new(64)),
            sample_cache: Mutex::new(Cache::new(128)),
            sfz_cache: Mutex::new(Cache::new(64)),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn index(&self) -> &PathIndex {
        self.index.get_or_init(|| PathIndex::build(&self.root))
    }

    /// Resolve a relative ref within one area (case-insensitive, any depth).
    fn resolve_area(&self, area: &AreaIndex, rel: &str) -> Option<PathBuf> {
        let norm = normalize_rel_path(rel).to_lowercase();
        if norm.is_empty() {
            return None;
        }
        if let Some(p) = area.find(&norm) {
            return Some(p);
        }
        let tail = strip_leading_parents(&norm);
        if tail != norm {
            return area.find(&tail);
        }
        None
    }

    /// Resolve a wavetable path (Tables area).
    pub fn resolve_wt_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        self.resolve_area(&self.index().tables, rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve a sample path (Samples area).
    pub fn resolve_sample_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        self.resolve_area(&self.index().samples, rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve an IR path (Impulses area).
    pub fn resolve_ir_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        self.resolve_area(&self.index().impulses, rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve an SFZ instrument path (Multisamples area).
    pub fn resolve_sfz_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        self.resolve_area(&self.index().multisamples, rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve an SFZ region sample ref: any depth under Multisamples, with
    /// `../` cross-over into Samples. Matches the proven scanner semantics.
    pub fn resolve_sfz_sample_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        let idx = self.index();
        if let Some(p) = self.resolve_area(&idx.multisamples, rel) {
            return Ok(p);
        }
        if let Some(p) = self.resolve_area(&idx.samples, rel) {
            return Ok(p);
        }
        Err(ContentError::Missing(rel.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!("tide-content-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn file(&self, rel: &str, bytes: &[u8]) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        }
        fn path(&self) -> PathBuf {
            self.0.clone()
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture_root(tag: &str) -> TempRoot {
        let r = TempRoot::new(tag);
        r.file("Tables/Analog/Basic Shapes.wav", b"RIFF");
        r.file("Tables/S2 Tables/Digital/FM Piano.wav", b"RIFF");
        r.file("Multisamples/Factory/Keys/Baby Grand Samples/XF 04 A-1.flac", b"fLaC");
        r.file("Multisamples/Factory/Plucked/Oud Samples/Oud 1.flac", b"fLaC");
        r.file("Samples/Factory Non-Tonal/Drum/Clap/808 Clap.flac", b"fLaC");
        r.file("Impulses/Factory/Medium/Maze.flac", b"fLaC");
        r
    }

    #[test]
    fn resolve_wt_direct_and_case_insensitive() {
        let r = fixture_root("wt");
        let reg = ContentRegistry::new(r.path());
        assert!(reg.resolve_wt_path("Analog/Basic Shapes.wav").is_ok());
        assert!(reg.resolve_wt_path("analog/basic shapes.wav").is_ok());
        assert!(reg.resolve_wt_path("/Analog/Basic Shapes.wav").is_ok());
        assert!(reg.resolve_wt_path("//Analog//Basic Shapes.wav").is_ok());
        assert!(reg.resolve_wt_path("S2 Tables/Digital/FM Piano.wav").is_ok());
    }

    #[test]
    fn resolve_sfz_any_depth_suffix() {
        let r = fixture_root("sfz");
        let reg = ContentRegistry::new(r.path());
        // ref relative to the pack's category dir (any depth)
        let p = reg.resolve_sfz_sample_path("Baby Grand Samples/XF 04 A-1.flac").unwrap();
        assert!(p.ends_with("Baby Grand Samples/XF 04 A-1.flac"));
        assert!(reg.resolve_sfz_sample_path("Oud Samples/Oud 1.flac").is_ok());
    }

    #[test]
    fn resolve_sfz_parent_cross_area() {
        let r = fixture_root("cross");
        let reg = ContentRegistry::new(r.path());
        let p = reg
            .resolve_sfz_sample_path("../../../../Samples/Factory Non-Tonal/Drum/Clap/808 Clap.flac")
            .unwrap();
        assert!(p.ends_with("808 Clap.flac"));
        assert!(p.to_string_lossy().contains("Samples"));
    }

    #[test]
    fn resolve_ir_case_insensitive() {
        let r = fixture_root("ir");
        let reg = ContentRegistry::new(r.path());
        assert!(reg.resolve_ir_path("Factory/Medium/maze.flac").is_ok());
    }

    #[test]
    fn resolve_missing_returns_missing() {
        let r = fixture_root("miss");
        let reg = ContentRegistry::new(r.path());
        assert_eq!(
            reg.resolve_wt_path("Analog/Nope.wav").unwrap_err(),
            ContentError::Missing("Analog/Nope.wav".into())
        );
        assert!(reg.resolve_sfz_sample_path("No Such/Sample.flac").is_err());
    }

    #[test]
    fn resolve_rejects_root_escape() {
        let r = fixture_root("escape");
        let reg = ContentRegistry::new(r.path());
        // ../ must not escape the content root; only indexed files resolve.
        assert!(reg.resolve_wt_path("../../../../etc/passwd").is_err());
        assert!(reg.resolve_sample_path("../../../secret.flac").is_err());
    }

    #[test]
    fn resolve_empty_and_backslash() {
        let r = fixture_root("bs");
        let reg = ContentRegistry::new(r.path());
        assert!(reg.resolve_wt_path("").is_err());
        assert!(reg.resolve_wt_path("Analog\\Basic Shapes.wav").is_ok());
    }

    #[test]
    fn cache_bounded_fifo_eviction() {
        let mut c: Cache<u32> = Cache::new(2);
        c.insert("a".into(), 1);
        c.insert("b".into(), 2);
        c.insert("c".into(), 3);
        assert_eq!(c.len(), 2);
        assert_eq!(c.get("a"), None); // oldest evicted
        assert_eq!(c.get("b"), Some(2));
        assert_eq!(c.get("c"), Some(3));
        c.insert("b".into(), 9); // duplicate key: no-op
        assert_eq!(c.get("b"), Some(2));
        assert_eq!(c.len(), 2);
    }
}
