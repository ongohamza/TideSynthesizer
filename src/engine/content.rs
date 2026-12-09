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
/// Hard bound on a single content file read (guards OOM before decode).
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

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
                // Skip symlinks so the index stays physically within the root
                // (a symlinked dir/file could point outside or to a huge tree).
                let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
                if md.file_type().is_symlink() {
                    continue;
                }
                if md.is_dir() {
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

/// Bounded insertion-order cache (FIFO eviction) with BOTH an entry cap and a
/// byte budget, so large legal content cannot OOM the host. Off-RT (Mutex) only.
struct Cache<V> {
    map: HashMap<String, (V, usize)>,
    order: std::collections::VecDeque<String>,
    cap: usize,
    byte_cap: usize,
    bytes: usize,
}
impl<V: Clone> Cache<V> {
    fn new(cap: usize, byte_cap: usize) -> Self {
        Self { map: HashMap::new(), order: std::collections::VecDeque::new(), cap, byte_cap, bytes: 0 }
    }
    fn get(&self, k: &str) -> Option<V> {
        self.map.get(k).map(|(v, _)| v.clone())
    }
    fn insert(&mut self, k: String, v: V, bytes: usize) {
        if self.map.contains_key(&k) {
            return;
        }
        while (self.map.len() >= self.cap || self.bytes + bytes > self.byte_cap)
            && !self.order.is_empty()
        {
            if let Some(old) = self.order.pop_front() {
                if let Some((_, b)) = self.map.remove(&old) {
                    self.bytes = self.bytes.saturating_sub(b);
                }
            }
        }
        self.order.push_back(k.clone());
        self.bytes += bytes;
        self.map.insert(k, (v, bytes));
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
            wt_cache: Mutex::new(Cache::new(64, 256 * 1024 * 1024)),
            sample_cache: Mutex::new(Cache::new(128, 512 * 1024 * 1024)),
            sfz_cache: Mutex::new(Cache::new(64, 16 * 1024 * 1024)),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn index(&self) -> &PathIndex {
        self.index.get_or_init(|| PathIndex::build(&self.root))
    }

    /// Resolve a normalized ref across the given areas (priority order): exact
    /// relpath or suffix match, then the `../`-stripped tail (cross-area refs).
    /// Only indexed files within the root resolve, so `../` can never escape.
    fn resolve_in(&self, areas: &[&AreaIndex], rel: &str) -> Option<PathBuf> {
        let norm = normalize_rel_path(rel).to_lowercase();
        if norm.is_empty() {
            return None;
        }
        for a in areas {
            if let Some(p) = a.find(&norm) {
                return Some(p);
            }
        }
        let tail = strip_leading_parents(&norm);
        if tail != norm {
            for a in areas {
                if let Some(p) = a.find(&tail) {
                    return Some(p);
                }
            }
        }
        None
    }

    /// Resolve a wavetable path. Restricted to the Tables area (wavetable refs
    /// are Tables-relative; cross-area fallback would risk resolving non-WT
    /// content as a wavetable on a basename collision).
    pub fn resolve_wt_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        let i = self.index();
        self.resolve_in(&[&i.tables], rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve a sample path (Samples area, cross-area fallback).
    pub fn resolve_sample_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        let i = self.index();
        self.resolve_in(&[&i.samples, &i.multisamples, &i.tables, &i.impulses], rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve an IR path (Impulses area, cross-area fallback).
    pub fn resolve_ir_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        let i = self.index();
        self.resolve_in(&[&i.impulses, &i.samples, &i.multisamples, &i.tables], rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve an SFZ instrument path (Multisamples area).
    pub fn resolve_sfz_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        let i = self.index();
        self.resolve_in(&[&i.multisamples, &i.samples], rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
    /// Resolve an SFZ region sample ref: any depth under Multisamples, with
    /// `../` cross-over into Samples. Matches the proven scanner semantics.
    pub fn resolve_sfz_sample_path(&self, rel: &str) -> Result<PathBuf, ContentError> {
        let i = self.index();
        self.resolve_in(&[&i.multisamples, &i.samples, &i.tables, &i.impulses], rel)
            .ok_or_else(|| ContentError::Missing(rel.to_string()))
    }
}

// ---- WAV wavetable loader (RIFF + `clm ` frame chunk, full depth) ----

fn u16le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Iterate RIFF/WAVE chunks as (id, payload). Truncated final chunk is clamped.
fn riff_chunks(bytes: &[u8]) -> Result<Vec<([u8; 4], &[u8])>, ContentError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(ContentError::Format("not RIFF/WAVE".into()));
    }
    let mut out = Vec::new();
    let mut o = 12usize;
    while o + 8 <= bytes.len() {
        let id: [u8; 4] = bytes[o..o + 4].try_into().unwrap();
        let size = u32le(&bytes[o + 4..o + 8]) as usize;
        let start = o + 8;
        let end = (start + size).min(bytes.len());
        out.push((id, &bytes[start..end]));
        o = end + (size & 1);
    }
    Ok(out)
}

/// Serum `clm ` chunk: `<!>2048 ...` declares the wavetable frame size.
fn clm_frame_size(clm: &[u8]) -> Option<usize> {
    let s = std::str::from_utf8(clm).ok()?;
    let i = s.find("<!>")? + 3;
    let digits: String = s[i..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Decode interleaved PCM16/24 or float32 to mono f32 (channel 0).
fn decode_mono_f32(data: &[u8], af: u16, bits: u16, channels: u16) -> Result<Vec<f32>, ContentError> {
    let ch = (channels.max(1)) as usize;
    let mut out = Vec::new();
    match (af, bits) {
        (1, 16) => {
            for fr in data.chunks_exact(2 * ch) {
                out.push(i16::from_le_bytes([fr[0], fr[1]]) as f32 / 32768.0);
            }
        }
        (1, 24) => {
            for fr in data.chunks_exact(3 * ch) {
                let mut v = (fr[0] as i32) | ((fr[1] as i32) << 8) | ((fr[2] as i32) << 16);
                if fr[2] & 0x80 != 0 {
                    v |= !0xFF_FFFF;
                }
                out.push(v as f32 / 8_388_608.0);
            }
        }
        (3, 32) => {
            for fr in data.chunks_exact(4 * ch) {
                out.push(f32::from_le_bytes([fr[0], fr[1], fr[2], fr[3]]));
            }
        }
        _ => return Err(ContentError::Format(format!("unsupported wav format af={af} bits={bits}"))),
    }
    Ok(out)
}

/// Linear-resample one frame to 2048 samples.
fn resample_frame(src: &[f32], dst: &mut [f32; WT_FRAME]) {
    let n = src.len();
    if n == WT_FRAME {
        dst.copy_from_slice(src);
        return;
    }
    if n == 0 {
        dst.fill(0.0);
        return;
    }
    for (i, d) in dst.iter_mut().enumerate() {
        let t = i as f32 * (n - 1) as f32 / (WT_FRAME - 1) as f32;
        let i0 = (t.floor() as usize).min(n - 1);
        let i1 = (i0 + 1).min(n - 1);
        let f = t - i0 as f32;
        *d = src[i0] * (1.0 - f) + src[i1] * f;
    }
}

/// Load a Serum wavetable WAV: full frame depth, frames resampled to 2048.
pub fn load_wav_wt(bytes: &[u8], name: &str) -> Result<WtTable, ContentError> {
    let chunks = riff_chunks(bytes)?;
    let fmt = chunks.iter().find(|(id, _)| id == b"fmt ").map(|(_, d)| *d)
        .ok_or_else(|| ContentError::Format("no fmt chunk".into()))?;
    if fmt.len() < 16 {
        return Err(ContentError::Format("short fmt chunk".into()));
    }
    let af = u16le(&fmt[0..2]);
    let channels = u16le(&fmt[2..4]);
    let bits = u16le(&fmt[14..16]);
    let data = chunks.iter().find(|(id, _)| id == b"data").map(|(_, d)| *d)
        .ok_or_else(|| ContentError::Format("no data chunk".into()))?;
    let clm = chunks.iter().find(|(id, _)| id == b"clm ").map(|(_, d)| *d);
    let frame_size = match clm {
        Some(d) => clm_frame_size(d)
            .ok_or_else(|| ContentError::Format("bad clm declaration".into()))?,
        None => WT_FRAME,
    };
    if frame_size == 0 || frame_size > 65536 {
        return Err(ContentError::Format("bad clm frame size".into()));
    }
    // Pre-decode bounds: derive frame count from the data size BEFORE allocating
    // the decoded buffer (a hostile/lying file must not allocate unbounded).
    let bytes_per = (bits / 8) as usize;
    let ch = channels.max(1) as usize;
    if bytes_per == 0 || ch > 8 {
        return Err(ContentError::Format("unsupported wav layout".into()));
    }
    let nframes = (data.len() / (bytes_per * ch)) / frame_size;
    if nframes == 0 {
        return Err(ContentError::Format("no complete frames".into()));
    }
    if nframes > MAX_WT_FRAMES {
        return Err(ContentError::Format("too many frames".into()));
    }
    let mono = decode_mono_f32(data, af, bits, channels)?;
    let mut frames = Vec::with_capacity(nframes);
    for f in 0..nframes {
        let mut dst = [0f32; WT_FRAME];
        resample_frame(&mono[f * frame_size..(f + 1) * frame_size], &mut dst);
        frames.push(dst);
    }
    Ok(WtTable { name: name.to_string(), frames })
}

// ---- FLAC loader (claxon) ----

/// Decode a FLAC file to interleaved f32 in [-1, 1].
pub fn load_flac(bytes: &[u8]) -> Result<SampleData, ContentError> {
    let mut reader = claxon::FlacReader::new(std::io::Cursor::new(bytes))
        .map_err(|e| ContentError::Format(format!("flac header: {e}")))?;
    let info = reader.streaminfo();
    if info.channels == 0 || info.channels > 8 {
        return Err(ContentError::Format("flac channel count".into()));
    }
    let channels = info.channels as u8;
    let bits = info.bits_per_sample.clamp(1, 32);
    let scale = (1u64 << (bits - 1)) as f32;
    let cap = MAX_SAMPLE_FRAMES * channels as usize;
    // Pre-check the declared total before decoding (when known).
    if let Some(total) = info.samples {
        if total > cap as u64 {
            return Err(ContentError::Format("flac too long".into()));
        }
    }
    let mut samples = Vec::new();
    for s in reader.samples() {
        let v = s.map_err(|e| ContentError::Format(format!("flac decode: {e}")))?;
        if samples.len() >= cap {
            return Err(ContentError::Format("flac too long".into()));
        }
        samples.push(v as f32 / scale);
    }
    Ok(SampleData { sample_rate: info.sample_rate, channels, samples })
}

// ---- SFZ region parser ----

impl Default for SfzRegion {
    fn default() -> Self {
        Self { lokey: 0, hikey: 127, pitch_keycenter: 60, lovel: 0, hivel: 127, sample: String::new() }
    }
}

fn parse_sfz_key(v: &str) -> Option<u8> {
    v.trim().parse::<u8>().ok()
}

/// Parse SFZ `<region>` zones (key/velocity ranges + sample). `sample=` values
/// run to end-of-line/next opcode (spaces preserved); `//` comments stripped.
/// `<group>` global opcodes are not inherited in P2b (zone mapping only).
pub fn parse_sfz(text: &str) -> SfzInstrument {
    let mut regions = Vec::new();
    let mut cur = SfzRegion::default();
    let mut in_region = false;
    for raw in text.lines() {
        let line = crate::serum::paths::strip_sfz_comment(raw);
        if line.contains("<region>") {
            if in_region && !cur.sample.is_empty() {
                regions.push(std::mem::take(&mut cur));
            }
            cur = SfzRegion::default();
            in_region = true;
        }
        if !in_region {
            continue;
        }
        let before = line.split("sample=").next().unwrap_or(line);
        for token in before.split_whitespace() {
            if let Some((k, v)) = token.split_once('=') {
                match k {
                    "lokey" => cur.lokey = parse_sfz_key(v).unwrap_or(cur.lokey),
                    "hikey" => cur.hikey = parse_sfz_key(v).unwrap_or(cur.hikey),
                    "pitch_keycenter" => cur.pitch_keycenter = parse_sfz_key(v).unwrap_or(cur.pitch_keycenter),
                    "lovel" => cur.lovel = parse_sfz_key(v).unwrap_or(cur.lovel),
                    "hivel" => cur.hivel = parse_sfz_key(v).unwrap_or(cur.hivel),
                    "key" => {
                        if let Some(k) = parse_sfz_key(v) {
                            cur.lokey = k; cur.hikey = k; cur.pitch_keycenter = k;
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(s) = crate::serum::paths::sfz_sample_refs(line).into_iter().next() {
            cur.sample = s;
        }
    }
    if in_region && !cur.sample.is_empty() {
        regions.push(cur);
    }
    SfzInstrument { regions }
}

// ---- Sample/IR loaders + registry resolve API ----

/// Decode interleaved PCM16/24 or float32 (all channels) to f32.
fn decode_interleaved_f32(data: &[u8], af: u16, bits: u16, channels: u16) -> Result<Vec<f32>, ContentError> {
    let ch = (channels.max(1)) as usize;
    let mut out = Vec::new();
    let push16 = |out: &mut Vec<f32>, fr: &[u8], c: usize| {
        out.push(i16::from_le_bytes([fr[2 * c], fr[2 * c + 1]]) as f32 / 32768.0);
    };
    match (af, bits) {
        (1, 16) => {
            for fr in data.chunks_exact(2 * ch) {
                for c in 0..ch { push16(&mut out, fr, c); }
            }
        }
        (1, 24) => {
            for fr in data.chunks_exact(3 * ch) {
                for c in 0..ch {
                    let b = &fr[3 * c..3 * c + 3];
                    let mut v = (b[0] as i32) | ((b[1] as i32) << 8) | ((b[2] as i32) << 16);
                    if b[2] & 0x80 != 0 { v |= !0xFF_FFFF; }
                    out.push(v as f32 / 8_388_608.0);
                }
            }
        }
        (3, 32) => {
            for fr in data.chunks_exact(4 * ch) {
                for c in 0..ch {
                    out.push(f32::from_le_bytes([fr[4 * c], fr[4 * c + 1], fr[4 * c + 2], fr[4 * c + 3]]));
                }
            }
        }
        _ => return Err(ContentError::Format(format!("unsupported wav format af={af} bits={bits}"))),
    }
    Ok(out)
}

/// Load a WAV as audio (samples/IRs), all channels interleaved.
pub fn load_wav_sample(bytes: &[u8]) -> Result<SampleData, ContentError> {
    let chunks = riff_chunks(bytes)?;
    let fmt = chunks.iter().find(|(id, _)| id == b"fmt ").map(|(_, d)| *d)
        .ok_or_else(|| ContentError::Format("no fmt chunk".into()))?;
    if fmt.len() < 16 {
        return Err(ContentError::Format("short fmt chunk".into()));
    }
    let af = u16le(&fmt[0..2]);
    let channels = u16le(&fmt[2..4]);
    let sample_rate = u32le(&fmt[4..8]);
    let bits = u16le(&fmt[14..16]);
    let data = chunks.iter().find(|(id, _)| id == b"data").map(|(_, d)| *d)
        .ok_or_else(|| ContentError::Format("no data chunk".into()))?;
    let bytes_per = (bits / 8) as usize;
    let ch = channels.max(1) as usize;
    if bytes_per == 0 || ch > 8 {
        return Err(ContentError::Format("unsupported wav layout".into()));
    }
    if data.len() / bytes_per > MAX_SAMPLE_FRAMES * ch {
        return Err(ContentError::Format("wav too long".into()));
    }
    let samples = decode_interleaved_f32(data, af, bits, channels)?;
    Ok(SampleData { sample_rate, channels: ch as u8, samples })
}

/// Load audio by extension (.flac → claxon, .wav → RIFF).
fn load_audio(path: &Path, bytes: &[u8]) -> Result<SampleData, ContentError> {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref() {
        Some("flac") => load_flac(bytes),
        Some("wav") => load_wav_sample(bytes),
        _ => Err(ContentError::Format(format!("unsupported audio extension: {}", path.display()))),
    }
}

impl ContentRegistry {
    fn read_file(&self, path: &Path) -> Result<Vec<u8>, ContentError> {
        let meta = std::fs::metadata(path).map_err(|e| ContentError::Io(e.to_string()))?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(ContentError::Format("file too large".into()));
        }
        std::fs::read(path).map_err(|e| ContentError::Io(e.to_string()))
    }

    /// Resolve + load a wavetable (cached, off-RT).
    pub fn resolve_wt(&self, rel: &str) -> Result<Arc<WtTable>, ContentError> {
        let key = normalize_rel_path(rel).to_lowercase();
        if let Some(c) = self.wt_cache.lock().unwrap().get(&key) {
            return Ok(c);
        }
        let path = self.resolve_wt_path(rel)?;
        let bytes = self.read_file(&path)?;
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let wt = Arc::new(load_wav_wt(&bytes, &name)?);
        let sz = wt.frames.len() * WT_FRAME * 4;
        self.wt_cache.lock().unwrap().insert(key, wt.clone(), sz);
        Ok(wt)
    }

    fn resolve_audio_cached(
        &self,
        cache: &Mutex<Cache<Arc<SampleData>>>,
        path: PathBuf,
        rel: &str,
    ) -> Result<Arc<SampleData>, ContentError> {
        let key = normalize_rel_path(rel).to_lowercase();
        if let Some(c) = cache.lock().unwrap().get(&key) {
            return Ok(c);
        }
        let bytes = self.read_file(&path)?;
        let sd = Arc::new(load_audio(&path, &bytes)?);
        let sz = sd.samples.len() * 4;
        cache.lock().unwrap().insert(key, sd.clone(), sz);
        Ok(sd)
    }

    /// Resolve + load a sample (Samples area; cached).
    pub fn resolve_sample(&self, rel: &str) -> Result<Arc<SampleData>, ContentError> {
        let path = self.resolve_sample_path(rel)?;
        self.resolve_audio_cached(&self.sample_cache, path, rel)
    }

    /// Resolve + load a convolution IR (Impulses area; cached).
    pub fn resolve_ir(&self, rel: &str) -> Result<Arc<SampleData>, ContentError> {
        let path = self.resolve_ir_path(rel)?;
        self.resolve_audio_cached(&self.sample_cache, path, rel)
    }

    /// Resolve + load an SFZ region sample (any-depth Multisamples/Samples).
    pub fn resolve_sfz_sample(&self, rel: &str) -> Result<Arc<SampleData>, ContentError> {
        let path = self.resolve_sfz_sample_path(rel)?;
        self.resolve_audio_cached(&self.sample_cache, path, rel)
    }

    /// Resolve + parse an SFZ instrument (cached).
    pub fn resolve_sfz(&self, rel: &str) -> Result<Arc<SfzInstrument>, ContentError> {
        let key = normalize_rel_path(rel).to_lowercase();
        if let Some(c) = self.sfz_cache.lock().unwrap().get(&key) {
            return Ok(c);
        }
        let path = self.resolve_sfz_path(rel)?;
        let bytes = self.read_file(&path)?;
        let text = String::from_utf8(bytes).map_err(|_| ContentError::Format("sfz not utf-8".into()))?;
        let inst = Arc::new(parse_sfz(&text));
        let sz = inst.regions.len() * 96;
        self.sfz_cache.lock().unwrap().insert(key, inst.clone(), sz);
        Ok(inst)
    }
}

static SHARED_CONTENT: OnceLock<Arc<ContentRegistry>> = OnceLock::new();

/// Default Serum content root (Linux ~/Documents/Xfer/Serum 2 Presets, or the
/// Windows equivalent). Overridable via TIDE_SERUM_ROOT.
pub fn default_serum_root() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(home).join("Documents").join("Xfer").join("Serum 2 Presets")
}

/// Process-wide shared content registry (off-RT). Root from TIDE_SERUM_ROOT or
/// the default Serum install location.
pub fn shared_content() -> Arc<ContentRegistry> {
    SHARED_CONTENT
        .get_or_init(|| {
            let root = std::env::var("TIDE_SERUM_ROOT")
                .ok()
                .map(PathBuf::from)
                .unwrap_or_else(default_serum_root);
            Arc::new(ContentRegistry::new(root))
        })
        .clone()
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
        let mut c: Cache<u32> = Cache::new(2, 1024);
        c.insert("a".into(), 1, 4);
        c.insert("b".into(), 2, 4);
        c.insert("c".into(), 3, 4);
        assert_eq!(c.len(), 2);
        assert_eq!(c.get("a"), None); // oldest evicted
        assert_eq!(c.get("b"), Some(2));
        assert_eq!(c.get("c"), Some(3));
        c.insert("b".into(), 9, 4); // duplicate key: no-op
        assert_eq!(c.get("b"), Some(2));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn cache_byte_budget_evicts() {
        let mut c: Cache<u32> = Cache::new(100, 100);
        c.insert("a".into(), 1, 60);
        c.insert("b".into(), 2, 60); // 120 > 100 → evict a
        assert_eq!(c.get("a"), None);
        assert_eq!(c.get("b"), Some(2));
        assert_eq!(c.len(), 1);
    }

    fn wav_bytes(af: u16, bits: u16, channels: u16, samples: &[u8], clm: Option<usize>) -> Vec<u8> {
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&af.to_le_bytes());
        fmt.extend_from_slice(&channels.to_le_bytes());
        fmt.extend_from_slice(&44100u32.to_le_bytes());
        fmt.extend_from_slice(&(44100u32 * channels as u32 * (bits as u32 / 8)).to_le_bytes());
        fmt.extend_from_slice(&(channels * (bits / 8)).to_le_bytes());
        fmt.extend_from_slice(&bits.to_le_bytes());
        let mut chunks = Vec::new();
        chunks.extend_from_slice(b"fmt ");
        chunks.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
        chunks.extend_from_slice(&fmt);
        if let Some(fs) = clm {
            let clm = format!("<!>{fs} 01000000 wavetable (www.xferrecords.com)");
            chunks.extend_from_slice(b"clm ");
            chunks.extend_from_slice(&(clm.len() as u32).to_le_bytes());
            chunks.extend_from_slice(clm.as_bytes());
            if clm.len() % 2 == 1 { chunks.push(0); }
        }
        chunks.extend_from_slice(b"data");
        chunks.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        chunks.extend_from_slice(samples);
        if samples.len() % 2 == 1 { chunks.push(0); }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((4 + chunks.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(&chunks);
        out
    }

    #[test]
    fn wav_float32_frames() {
        let tau = std::f32::consts::TAU;
        let mut data = Vec::new();
        for i in 0..2048 { data.extend_from_slice(&(i as f32 * tau / 2048.0).sin().to_le_bytes()); }
        for i in 0..2048 { data.extend_from_slice(&(i as f32 / 2048.0).to_le_bytes()); }
        let wt = load_wav_wt(&wav_bytes(3, 32, 1, &data, Some(2048)), "T").unwrap();
        assert_eq!(wt.frames.len(), 2);
        assert!((wt.frames[0][512] - (512.0f32 * tau / 2048.0).sin()).abs() < 1e-5);
        assert!((wt.frames[1][1024] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn wav_pcm16_frames() {
        let mut data = Vec::new();
        for _ in 0..2 {
            for i in 0..2048i32 { data.extend_from_slice(&((i - 1024) as i16).to_le_bytes()); }
        }
        let wt = load_wav_wt(&wav_bytes(1, 16, 1, &data, Some(2048)), "T").unwrap();
        assert_eq!(wt.frames.len(), 2);
        assert!(wt.frames[0][1024].abs() < 1e-4);
        assert!((wt.frames[0][2047] - 1023.0 / 32768.0).abs() < 1e-4);
    }

    #[test]
    fn wav_pcm24_frames() {
        let mut data = Vec::new();
        for _ in 0..2 {
            for i in 0..2048i32 {
                let v = (i - 1024) * 256; // 24-bit range
                let b = v.to_le_bytes();
                data.extend_from_slice(&b[0..3]);
            }
        }
        let wt = load_wav_wt(&wav_bytes(1, 24, 1, &data, Some(2048)), "T").unwrap();
        assert_eq!(wt.frames.len(), 2);
        assert!(wt.frames[0][1024].abs() < 1e-4);
        assert!((wt.frames[0][2047] - (1023.0 * 256.0) / 8_388_608.0).abs() < 1e-4);
        // negative sample pins 24-bit sign extension (i=0 → -1024*256)
        assert!((wt.frames[0][0] - (-1024.0 * 256.0) / 8_388_608.0).abs() < 1e-4);
    }

    #[test]
    fn wav_clm_frame_size_resample() {
        let mut data = Vec::new();
        for _ in 0..2 {
            for i in 0..1024 { data.extend_from_slice(&(i as f32 / 1024.0).to_le_bytes()); }
        }
        let wt = load_wav_wt(&wav_bytes(3, 32, 1, &data, Some(1024)), "T").unwrap();
        assert_eq!(wt.frames.len(), 2);
        assert_eq!(wt.frames[0].len(), 2048);
        assert!((wt.frames[0][1024] - 0.5).abs() < 0.01);
    }

    #[test]
    fn wav_malformed_format_error() {
        assert!(matches!(load_wav_wt(b"not a wav", "T"), Err(ContentError::Format(_))));
        let bad_af = wav_bytes(99, 16, 1, &vec![0; 4096], Some(2048));
        assert!(matches!(load_wav_wt(&bad_af, "T"), Err(ContentError::Format(_))));
    }

    // Synthetic FLAC: mono 16-bit 44100 Hz, 64 samples of 0.5*sin(2πi/16),
    // generated once via the `flac` CLI (no Xfer content).
    const FLAC_FIXTURE: &[u8] = &[
        102, 76, 97, 67, 0, 0, 0, 34, 16, 0, 16, 0, 0, 0, 78, 0,
        0, 78, 10, 196, 64, 240, 0, 0, 0, 64, 118, 176, 152, 5, 21, 76,
        0, 145, 73, 104, 243, 177, 109, 97, 192, 254, 132, 0, 0, 40, 32, 0,
        0, 0, 114, 101, 102, 101, 114, 101, 110, 99, 101, 32, 108, 105, 98, 70,
        76, 65, 67, 32, 49, 46, 53, 46, 48, 32, 50, 48, 50, 53, 48, 50,
        49, 49, 0, 0, 0, 0, 255, 248, 105, 8, 0, 63, 160, 70, 0, 0,
        24, 125, 45, 64, 59, 32, 180, 28, 45, 128, 26, 231, 139, 0, 173, 220,
        189, 87, 252, 185, 40, 116, 240, 129, 114, 42, 47, 74, 221, 203, 213, 127,
        203, 146, 135, 79, 8, 23, 34, 162, 244, 173, 220, 189, 87, 252, 185, 40,
        116, 240, 129, 114, 42, 47, 74, 221, 203, 213, 127, 203, 146, 135, 79, 8,
        23, 0, 122, 126,
    ];

    #[test]
    fn flac_decodes_to_f32() {
        let sd = load_flac(FLAC_FIXTURE).unwrap();
        assert_eq!(sd.sample_rate, 44100);
        assert_eq!(sd.channels, 1);
        assert_eq!(sd.samples.len(), 64);
        assert!(sd.samples[0].abs() < 1e-4);
        assert!((sd.samples[4] - 0.5).abs() < 1e-3, "i=4 → 0.5·sin(π/2)=0.5, got {}", sd.samples[4]);
        assert!(matches!(load_flac(b"not flac"), Err(ContentError::Format(_))));
    }

    #[test]
    fn sfz_parses_regions() {
        let text = "<group> amp_veltrack=0 ampeg_release=0.85\n\
                    <region> hikey=23 pitch_keycenter=21 hivel=41 sample=Baby Grand Samples/XF 04 A-1.flac\n\
                    <region> lokey=24 hikey=26 pitch_keycenter=24 lovel=42 hivel=69 sample=Baby Grand Samples/XF 05 C0.flac\n";
        let inst = parse_sfz(text);
        assert_eq!(inst.regions.len(), 2);
        let r0 = &inst.regions[0];
        assert_eq!(r0.hikey, 23);
        assert_eq!(r0.pitch_keycenter, 21);
        assert_eq!(r0.hivel, 41);
        assert_eq!(r0.lovel, 0);
        assert_eq!(r0.sample, "Baby Grand Samples/XF 04 A-1.flac");
        let r1 = &inst.regions[1];
        assert_eq!(r1.lokey, 24);
        assert_eq!(r1.hikey, 26);
        assert_eq!(r1.lovel, 42);
        assert_eq!(r1.hivel, 69);
        assert_eq!(r1.sample, "Baby Grand Samples/XF 05 C0.flac");
    }

    #[test]
    fn sfz_key_opcode_and_comments() {
        let inst = parse_sfz("// comment sample=ignored.flac\n<region> key=60 sample=My Sample.flac\n");
        assert_eq!(inst.regions.len(), 1);
        assert_eq!(inst.regions[0].lokey, 60);
        assert_eq!(inst.regions[0].hikey, 60);
        assert_eq!(inst.regions[0].pitch_keycenter, 60);
        assert_eq!(inst.regions[0].sample, "My Sample.flac");
    }

    #[test]
    fn parse_sfz_double_slash_path_not_comment() {
        let inst = parse_sfz("<region> key=60 sample=Balafon Samples//XFBalafon 01 G2.flac\n");
        assert_eq!(inst.regions.len(), 1);
        assert_eq!(inst.regions[0].sample, "Balafon Samples//XFBalafon 01 G2.flac");
    }

    #[test]
    fn resolve_wt_loads_and_caches() {
        let r = TempRoot::new("wtload");
        let mut data = Vec::new();
        for _ in 0..2 {
            for i in 0..2048 { data.extend_from_slice(&(i as f32 / 2048.0).to_le_bytes()); }
        }
        r.file("Tables/Analog/Test.wav", &wav_bytes(3, 32, 1, &data, Some(2048)));
        let reg = ContentRegistry::new(r.path());
        let a = reg.resolve_wt("Analog/Test.wav").unwrap();
        assert_eq!(a.frames.len(), 2);
        assert_eq!(a.name, "Test");
        let b = reg.resolve_wt("analog/test.wav").unwrap();
        assert!(Arc::ptr_eq(&a, &b), "second resolve hits cache");
    }

    #[test]
    fn resolve_sample_and_ir_flac() {
        let r = TempRoot::new("samp");
        r.file("Samples/Factory/kick.flac", FLAC_FIXTURE);
        r.file("Impulses/Factory/hall.flac", FLAC_FIXTURE);
        let reg = ContentRegistry::new(r.path());
        let s = reg.resolve_sample("Factory/kick.flac").unwrap();
        assert_eq!(s.samples.len(), 64);
        assert_eq!(s.sample_rate, 44100);
        let ir = reg.resolve_ir("Factory/hall.flac").unwrap();
        assert_eq!(ir.samples.len(), 64);
    }

    #[test]
    fn resolve_sfz_sample_any_depth_and_instrument() {
        let r = TempRoot::new("sfzload");
        r.file("Multisamples/Factory/Keys/Pack Samples/note.flac", FLAC_FIXTURE);
        r.file("Multisamples/Factory/Keys/inst.sfz",
            b"<region> key=60 sample=Pack Samples/note.flac\n");
        let reg = ContentRegistry::new(r.path());
        let s = reg.resolve_sfz_sample("Pack Samples/note.flac").unwrap();
        assert_eq!(s.samples.len(), 64);
        let inst = reg.resolve_sfz("Factory/Keys/inst.sfz").unwrap();
        assert_eq!(inst.regions.len(), 1);
        assert_eq!(inst.regions[0].sample, "Pack Samples/note.flac");
    }

    #[test]
    fn resolve_missing_badge_error() {
        let r = TempRoot::new("missload");
        let reg = ContentRegistry::new(r.path());
        assert!(matches!(reg.resolve_wt("Nope.wav"), Err(ContentError::Missing(_))));
        assert!(matches!(reg.resolve_sample("Nope.flac"), Err(ContentError::Missing(_))));
        assert!(matches!(reg.resolve_sfz_sample("Nope.flac"), Err(ContentError::Missing(_))));
    }

    /// Env-gated (TIDE_SERUM_ROOT): resolve every content ref in the real
    /// factory corpus, matching the Python scanner's 100% resolution. Also
    /// loads one of each kind to verify the decoders on real files.
    #[test]
    #[ignore]
    fn resolve_entire_local_corpus() {
        use crate::serum::{parse, PVal};
        use std::collections::BTreeSet;
        let root = std::env::var("TIDE_SERUM_ROOT").expect("TIDE_SERUM_ROOT not set");
        let reg = ContentRegistry::new(PathBuf::from(&root));
        let factory = Path::new(&root).join("Presets").join("Factory");
        let (mut wt, mut samp, mut sfz, mut ir) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let mut stack = vec![factory];
        let mut npreset = 0u32;
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().map(|x| x == "SerumPreset").unwrap_or(false) {
                    let sp = parse(&std::fs::read(&p).unwrap()).unwrap();
                    npreset += 1;
                    for i in 0..3 {
                        let Some(o) = sp.modules.get(&format!("Oscillator{i}")) else { continue };
                        if let Some(PVal::Map(w)) = o.extra.get(&format!("WTOsc{i}")) {
                            if let Some(PVal::Text(t)) = w.get("relativePathToWT") {
                                wt.insert(normalize_rel_path(t));
                            }
                        }
                        if let Some(PVal::Map(s)) = o.extra.get(&format!("SampleOsc{i}")) {
                            if let Some(PVal::Text(t)) = s.get("samplePathRelative") {
                                samp.insert(normalize_rel_path(t));
                            }
                        }
                        if let Some(PVal::Map(m)) = o.extra.get(&format!("MultiSampleOsc{i}")) {
                            if let Some(PVal::Text(t)) = m.get("embedded_sfz") {
                                for r in crate::serum::paths::sfz_sample_refs(t) {
                                    sfz.insert(normalize_rel_path(&r));
                                }
                            }
                        }
                    }
                    for r in 0..3 {
                        if let Some(PVal::List(fxs)) =
                            sp.modules.get(&format!("FXRack{r}")).and_then(|m| m.extra.get("FX"))
                        {
                            for fx in fxs {
                                if let PVal::Map(m) = fx {
                                    if let Some(PVal::Map(c)) = m.get("FXConv") {
                                        if let Some(PVal::Text(t)) = c.get("relativePathToIR") {
                                            ir.insert(normalize_rel_path(t));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(npreset, 626);
        let mut missing = Vec::new();
        for r in &wt { if reg.resolve_wt_path(r).is_err() { missing.push(format!("wt {r}")); } }
        for r in &samp { if reg.resolve_sample_path(r).is_err() { missing.push(format!("samp {r}")); } }
        for r in &ir { if reg.resolve_ir_path(r).is_err() { missing.push(format!("ir {r}")); } }
        for r in &sfz { if reg.resolve_sfz_sample_path(r).is_err() { missing.push(format!("sfz {r}")); } }
        assert!(missing.is_empty(), "{} missing: {:?}", missing.len(), &missing[..missing.len().min(10)]);
        // Load one of each kind to verify decoders on real files.
        if let Some(r) = wt.iter().next() {
            assert!(!reg.resolve_wt(r).unwrap().frames.is_empty());
        }
        if let Some(r) = samp.iter().next() {
            assert!(!reg.resolve_sample(r).unwrap().samples.is_empty());
        }
        if let Some(r) = ir.iter().next() {
            assert!(!reg.resolve_ir(r).unwrap().samples.is_empty());
        }
        eprintln!("resolved wt={} samp={} sfz={} ir={}", wt.len(), samp.len(), sfz.len(), ir.len());
    }
}
