# Tooltip, Contrast & Visual-Stability Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (native, user-supplied) to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Fix unreadable hover tooltips, dark-on-dark display-well text, and visualizer flicker; keep all four styles upgraded; add regression guards.
**Architecture:** Centralized opaque tooltip helper; per-theme derived contrast-checked display inks; retained last snapshot so empty queues never render blank; WCAG + native pixel regressions.
**Tech Stack:** Rust (iced 0.14 / nice-plug-iced 0.5), python-xlib + Pillow native harness.
**Spec:** docs/superpowers/specs/2026-12-06-tooltip-contrast-visual-stability-design.md

## Global Constraints
- `--locked` for all cargo; env RUSTUP_HOME/CARGO_HOME/RUSTUP_TOOLCHAIN=stable/CARGO_TARGET_DIR=$PWD/work/{toolchain,cargo,target}.
- No new CSS tokens; no DSP/param/vendor/queue-lifetime edits; no style removals.
- WCAG: active text ≥4.5, secondary ≥3.0.
- Commit locally, never push.

## Review Focus
- Hover over any inert control on a light theme: hint must be opaque + readable, never bare text over neighbors.
- silver-signal Init/field/Play-label: text must be readable on the dark well.
- ivory search/NO SIGNAL: secondary text readable on the light well.
- Idle + mouse-move: visualizer must never drop to a blank frame.
- Clicking each of the 4 style pills must visibly switch the render.

---

### Task 1: Contrast helper + derived display inks
**Files:** Modify `src/editor/theme/palette.rs`; Test `src/editor/theme/tests.rs`.
**Interfaces:** Produces `Palette.display_text: u32`, `Palette.display_muted: u32`,
`pub fn wcag_contrast(a: u32, b: u32) -> f32`, `pub fn readable_on_display(p: &Palette, preferred: u32) -> u32`.
- [ ] Write failing tests: for each builtin theme, `wcag_contrast(display, display_text) >= 4.5`, `wcag_contrast(display, display_muted) >= 3.0`, `wcag_contrast(panel, text) >= 4.5`, `wcag_contrast(selection, selection_text) >= 4.5`; silver `display_text` != `text`.
- [ ] Run → fail (fields missing).
- [ ] Implement sRGB→linear luminance + ratio + candidate pick in `from_theme`.
- [ ] Run → pass. Commit.

### Task 2: Use derived inks on display wells
**Files:** Modify `shell.rs:167,186,222`, `widgets.rs:202,336-340`, `pages.rs:428-438`.
- [ ] Replace well-text with `display_text` / `readable_on_display` / `display_muted` per spec.
- [ ] `cargo test --locked` pass; build release. Commit.

### Task 3: Centralized opaque tooltip
**Files:** Modify `widgets.rs` (add `hint_tooltip`, refactor 4 sites).
- [ ] Add helper; refactor knob_observed/toggle/field_observed/wheel.
- [ ] Build; native hover capture shows opaque panel bg. Commit.

### Task 4: Retained snapshot (flicker fix)
**Files:** Modify `model.rs` (UiState.last_visual + Default), `pages.rs::play(&mut UiState)`,
`visual/widget.rs::visual_element(&mut UiState)`, `editor.rs:735`.
- [ ] Add field; retain newest then clone retained; update signatures/caller.
- [ ] Add unit test: empty queue after a consumed snapshot still yields retained (via visual_element or a small retain fn).
- [ ] `cargo test` pass. Commit.

### Task 5: Native regression harnesses
**Files:** Create `gui-review/native-hover-contrast.py`, `gui-review/native-flicker.py`; extend `native-visual-fix.py` (4-pill/switch + distinctness).
- [ ] Implement asserts per spec; run → pass. Commit.

### Task 6: Full verification + ship
- [ ] `cargo test --locked` + `--features standalone`; native-visual-fix 40/40+; input-lifecycle 15/15; hover-contrast; flicker.
- [ ] Rebuild/re-stage/re-validate 4 artifacts; refresh MANIFEST + docs + ledger.
- [ ] Commit locally (no push).