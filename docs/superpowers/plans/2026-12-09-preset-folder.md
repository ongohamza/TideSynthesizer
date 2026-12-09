# Preset Folder + Installer Choice Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`).

**Goal:** Make the 626 Serum factory presets real files in a configurable Tide preset folder (default `~/Documents/Tide/Presets`), browsable/playable in-app; add a Settings preset-folder picker; add a Windows installer preset-folder choice (default `Documents\Tide`).

**Architecture:** New `src/preset_store.rs` (default dir, seed embedded factory presets as JSON, scan folder → `PatchV2`, atomic save). Browser loads from the scanned folder. Settings persist `preset_folder` in `AppearancePrefs` (add Windows config-dir branch). NSIS installer gains a preset-dir page, installs preset JSONs, and writes the chosen folder into the app config.

**Tech Stack:** Rust 2024; existing `rfd` (folder picker), `serde_json`, NSIS 3.10 (Wine). No new deps.

**Spec:** docs/superpowers/specs/2026-12-09-preset-folder-design.md

## Global Constraints
- Default preset folder `~/Documents/Tide/Presets` (HOME/USERPROFILE); `TIDE_PRESET_DIR` env override.
- Preset files are `PatchV2` JSON, bounded by `MAX_PATCH_BYTES` (256 KiB); invalid files skipped, not fatal.
- Seeding is idempotent (never overwrite an existing user file).
- Init sound + existing tests unchanged; RT path untouched (all folder IO off-RT).
- Original host param IDs preserved.
- Both Linux + Windows builds updated; Windows installer rebuilt with latest Tide.

## Review Focus
1. Folder scan: invalid/oversized JSON skipped; empty/missing dir → factory fallback; deterministic order.
2. Seeding idempotent: re-running never clobbers user edits; missing dir created.
3. Settings change: changing folder rescans; persist survives restart; Windows config dir resolves.
4. Installer: chosen folder honored by app; default Documents\Tide; presets installed.
5. Save As writes to disk and appears in browser; no RT allocation.

---

### Task 1: preset_store module (default dir, seed, scan, save) + tests
**Files:** Create `src/preset_store.rs`; modify `src/lib.rs` (mod).
**Interfaces:** Produces `default_preset_dir() -> PathBuf`, `resolve_preset_dir(pref: &str) -> PathBuf`, `seed_factory_presets(dir: &Path) -> std::io::Result<usize>`, `scan_presets(dir: &Path) -> Vec<PatchV2>`, `save_preset_v2(dir: &Path, p: &PatchV2) -> std::io::Result<PathBuf>`.
- [ ] Step 1: failing tests (tempdir): scan reads valid JSON + skips invalid/oversized; seed writes 626 + idempotent; save round-trips; resolve honors pref/env/default.
- [ ] Step 2: run → FAIL.
- [ ] Step 3: implement module (mirror theme store bounded-read + atomic-write).
- [ ] Step 4: run → PASS + suite.
- [ ] Step 5: commit `feat(presets): preset_store folder seed/scan/save`.

### Task 2: Browser folder load + Save As to disk + editor wiring
**Files:** modify `src/patch.rs` (Browser::with_presets), `src/editor.rs` (Panel::new boot seed+scan, handle_preset Save writes disk).
- [ ] Step 1: failing test Browser::with_presets lists provided presets; save_as + disk write round-trip.
- [ ] Step 2: run → FAIL.
- [ ] Step 3: implement; Panel::new seeds default folder + scans into browser; Save writes via save_preset_v2 + rescans.
- [ ] Step 4: run → PASS + suite.
- [ ] Step 5: commit `feat(presets): browser loads folder + Save As to disk`.

### Task 3: Settings preset-folder picker + persistence + Windows config dir
**Files:** modify `src/editor/theme/store.rs` (AppearancePrefs.preset_folder + Windows config_dir), `src/editor/model.rs` (AppearanceAction + UiState.preset_folder), `src/editor.rs` (appearance handler + folder dialog + persist), `src/editor/shell.rs` (PRESETS panel).
- [ ] Step 1: failing test prefs round-trip preset_folder (serde default); config_dir Windows branch.
- [ ] Step 2: run → FAIL.
- [ ] Step 3: implement picker (text_input + Browse via rfd pick_folder), apply rescans browser, persist.
- [ ] Step 4: run → PASS + suite + GUI harnesses.
- [ ] Step 5: commit `feat(settings): configurable preset folder + picker`.

### Task 4: Windows installer preset-folder page + preset payload
**Files:** modify `packaging/Tide.nsi`, `packaging/build-windows-installer.sh`, `packaging/test-windows-installer.sh`.
- [ ] Step 1: stage preset JSONs into payload/presets (from embedded bank via a small generator or scan default dir).
- [ ] Step 2: NSIS custom dir page (Var PresetDir default $DOCUMENTS\Tide), install presets, write config preset_folder.
- [ ] Step 3: build installer + test harness verifies preset folder + files.
- [ ] Step 4: commit `feat(installer): preset folder choice + preset payload`.

### Task 5: build both platforms + installer + RC + QA + commit
- [ ] Build Linux + Windows; run full gates; rebuild installer; refresh RC; QA note; final commit.

**DoD:** presets browsable from configurable folder; Settings picker; installer choice; both platforms + installer updated; all committed.
