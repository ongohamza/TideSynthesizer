//! Appearance persistence and bounded theme file IO.
//!
//! Preferences live outside the host sound state. Writes go through a
//! same-directory temporary file plus `fs::rename` (which replaces an existing
//! target on both Linux and Windows per the Rust standard library); a failed
//! write retains the previous file and the previous committed preference.

use super::compile::{self, MAX_UTF8_BYTES};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppearancePrefs {
    pub scene: String,
    pub visualizer: String,
    pub quality: String,
    pub reduced_motion: bool,
    pub animation_pause: bool,
    pub committed_source: String,
    pub committed_id: String,
    /// User preset folder (empty = default ~/Documents/Tide/Presets).
    #[serde(default)]
    pub preset_folder: String,
}

impl Default for AppearancePrefs {
    fn default() -> Self {
        Self {
            scene: "midnight-matrix".to_string(),
            visualizer: "spectral-flow".to_string(),
            quality: "balanced".to_string(),
            reduced_motion: false,
            animation_pause: false,
            committed_source: include_str!("builtin/midnight-matrix.css").to_string(),
            committed_id: "midnight-matrix".to_string(),
            preset_folder: String::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("tide");
    }
    // Windows: %APPDATA%\tide (roaming), else %USERPROFILE%\.config\tide.
    if let Ok(appdata) = std::env::var("APPDATA")
        && !appdata.is_empty()
    {
        return PathBuf::from(appdata).join("tide");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".config").join("tide");
    }
    if let Ok(profile) = std::env::var("USERPROFILE")
        && !profile.is_empty()
    {
        return PathBuf::from(profile).join(".config").join("tide");
    }
    PathBuf::from(".tide")
}

pub fn prefs_path() -> PathBuf {
    config_dir().join("appearance.json")
}

pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

pub fn load_prefs(path: &Path) -> std::io::Result<AppearancePrefs> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AppearancePrefs::default()),
        Err(e) => Err(e),
    }
}

pub fn save_prefs_atomic(path: &Path, prefs: &AppearancePrefs) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(prefs)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    write_atomic(path, text.as_bytes())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent"))?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "tide".into()),
        std::process::id()
    ));
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.flush()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Bounded UTF-8 read: at most `MAX_UTF8_BYTES` + 1, extension-agnostic.
pub fn read_theme_source_bounded(path: &Path) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let mut buf = Vec::new();
    file.take((MAX_UTF8_BYTES + 1) as u64)
        .read_to_end(&mut buf)?;
    if buf.len() > MAX_UTF8_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("theme exceeds the {MAX_UTF8_BYTES} byte limit"),
        ));
    }
    String::from_utf8(buf)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
}

pub fn write_theme_atomic(path: &Path, css: &str) -> std::io::Result<()> {
    write_atomic(path, css.as_bytes())
}

pub struct UserTheme {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

/// Scan the user themes directory; invalid files are skipped, not fatal.
pub fn list_user_themes() -> Vec<UserTheme> {
    let dir = themes_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("css") {
            continue;
        }
        let Ok(source) = read_theme_source_bounded(&path) else {
            continue;
        };
        let Ok(theme) = compile::compile(&source) else {
            continue;
        };
        out.push(UserTheme {
            id: theme.id.clone(),
            name: theme.name.clone(),
            path,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}
#[cfg(test)]
mod preset_prefs_tests {
    use super::*;

    #[test]
    fn preset_folder_serde_default_and_roundtrip() {
        // Old config without preset_folder must still parse (serde default).
        let old = r#"{"scene":"midnight-matrix","visualizer":"spectral-flow","quality":"balanced","reduced_motion":false,"animation_pause":false,"committed_source":"","committed_id":"midnight-matrix"}"#;
        let p: AppearancePrefs = serde_json::from_str(old).unwrap();
        assert!(p.preset_folder.is_empty());
        // Round-trip a custom folder.
        let mut q = AppearancePrefs::default();
        q.preset_folder = "/custom/presets".into();
        let json = serde_json::to_string(&q).unwrap();
        let r: AppearancePrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(r.preset_folder, "/custom/presets");
    }
}
