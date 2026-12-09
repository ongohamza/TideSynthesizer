//! User preset folder: seed the embedded Serum factory bank as real JSON files,
//! scan a folder into the browser, and save presets atomically. All IO is off-RT.
//! Mirrors the theme store's bounded-read + atomic-write conventions; invalid
//! files are skipped, never fatal.

use crate::patch::{factory_patches_v2, PatchV2, MAX_PATCH_BYTES};
use std::path::{Path, PathBuf};

/// Default preset folder: `~/Documents/Tide/Presets` (HOME or USERPROFILE).
/// `TIDE_PRESET_DIR` overrides for testing / portable installs.
pub fn default_preset_dir() -> PathBuf {
    if let Ok(d) = std::env::var("TIDE_PRESET_DIR")
        && !d.is_empty()
    {
        return PathBuf::from(d);
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("Documents").join("Tide").join("Presets")
}

/// Resolve the active preset folder: a non-empty preference wins, else default.
pub fn resolve_preset_dir(pref: &str) -> PathBuf {
    if pref.trim().is_empty() {
        default_preset_dir()
    } else {
        PathBuf::from(pref.trim())
    }
}

/// Read an installer-written folder override (`<config_dir>/preset_folder.txt`).
/// Returns None if absent/empty. The Windows installer records the chosen preset
/// folder here so the app honors it without clobbering appearance preferences.
pub fn read_folder_override(config_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(config_dir.join("preset_folder.txt")).ok()?;
    let t = text.trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}

/// Write the embedded factory presets into `dir` as `{id}.json`, skipping any
/// file that already exists (idempotent — never clobbers user edits). Returns
/// the number of files newly written.
pub fn seed_factory_presets(dir: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let mut written = 0;
    for p in factory_patches_v2() {
        if p.id == "init" {
            continue;
        }
        let path = dir.join(format!("{}.json", p.id));
        if path.exists() {
            continue;
        }
        let json = p.to_json();
        if json.len() > MAX_PATCH_BYTES {
            continue;
        }
        write_atomic(&path, json.as_bytes())?;
        written += 1;
    }
    Ok(written)
}

/// Scan `dir` for `*.json` presets (bounded read + validate); invalid/oversized
/// files are skipped. Sorted by name for a stable browser order.
pub fn scan_presets(dir: &Path) -> Vec<PatchV2> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if meta.len() as usize > MAX_PATCH_BYTES {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(p) = PatchV2::from_json(&text) else { continue };
        out.push(p);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    out
}

/// Save a preset into `dir` as `{id}.json` (atomic). Returns the written path.
pub fn save_preset_v2(dir: &Path, p: &PatchV2) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let json = p.to_json();
    if json.len() > MAX_PATCH_BYTES {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "patch too large"));
    }
    let path = dir.join(format!("{}.json", p.id));
    write_atomic(&path, json.as_bytes())?;
    Ok(path)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent")
    })?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "preset".into()),
        std::process::id()
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tide-preset-test-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn resolve_honors_pref_and_default() {
        assert_eq!(resolve_preset_dir("/custom/path"), PathBuf::from("/custom/path"));
        assert_eq!(resolve_preset_dir("  "), default_preset_dir());
        assert!(default_preset_dir().ends_with("Documents/Tide/Presets"));
    }

    #[test]
    fn seed_writes_factory_and_idempotent() {
        let d = tempdir("seed");
        let n = seed_factory_presets(&d).unwrap();
        assert!(n >= 600, "must seed the factory bank: {n}");
        // second run writes nothing (idempotent).
        let n2 = seed_factory_presets(&d).unwrap();
        assert_eq!(n2, 0, "re-seed must not rewrite");
        let scanned = scan_presets(&d);
        assert!(scanned.len() >= 600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn seed_does_not_clobber_user_edit() {
        let d = tempdir("clobber");
        seed_factory_presets(&d).unwrap();
        let first = scan_presets(&d)[0].id.clone();
        let path = d.join(format!("{first}.json"));
        std::fs::write(&path, "{\"custom\":true}").unwrap();
        seed_factory_presets(&d).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"custom\":true}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn scan_skips_invalid_and_oversized() {
        let d = tempdir("scan");
        // valid preset
        let p = factory_patches_v2().into_iter().find(|p| p.id != "init").unwrap();
        std::fs::write(d.join("good.json"), p.to_json()).unwrap();
        // invalid json
        std::fs::write(d.join("bad.json"), "not json").unwrap();
        // wrong extension ignored
        std::fs::write(d.join("note.txt"), "hello").unwrap();
        // oversized
        std::fs::write(d.join("big.json"), vec![b'x'; MAX_PATCH_BYTES + 1]).unwrap();
        let scanned = scan_presets(&d);
        assert_eq!(scanned.len(), 1, "only the valid preset loads");
        assert_eq!(scanned[0].id, p.id);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn scan_missing_dir_empty() {
        let d = tempdir("missing");
        let _ = std::fs::remove_dir_all(&d);
        assert!(scan_presets(&d).is_empty());
    }

    #[test]
    fn save_roundtrip() {
        let d = tempdir("save");
        let p = factory_patches_v2().into_iter().find(|p| p.id != "init").unwrap();
        let path = save_preset_v2(&d, &p).unwrap();
        assert!(path.exists());
        let loaded = scan_presets(&d);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, p.id);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Installer payload generator: write the factory presets as JSON files into
    /// `$TIDE_PRESET_OUT`. Run with `TIDE_PRESET_OUT=... cargo test ... -- --ignored`.
    #[test]
    #[ignore]
    fn export_factory_preset_files() {
        let out = std::env::var("TIDE_PRESET_OUT").expect("TIDE_PRESET_OUT");
        let dir = PathBuf::from(out);
        let n = seed_factory_presets(&dir).unwrap();
        // seed is idempotent; ensure the full bank is present regardless.
        let total = scan_presets(&dir).len();
        assert!(total >= 600, "factory bank must export: {total}");
        eprintln!("exported {n} new preset files ({total} total) to {}", dir.display());
    }
}
