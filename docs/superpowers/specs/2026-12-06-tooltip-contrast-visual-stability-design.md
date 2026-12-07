# Tooltip, Contrast & Visual-Stability Fix — Design

**Date:** 2026-12-06
**Status:** approved by user (build mode)
**Scope:** `src/editor/widgets.rs`, `shell.rs`, `pages.rs`, `theme/palette.rs`, `model.rs`,
`editor.rs`, `visual/widget.rs` + tests/harness. No DSP/param/vendor/queue-lifetime changes.

## Intent / why
User review found three defect classes in the native GUI preview:
1. Hover hints render as bare transparent text over other controls (unreadable).
2. Filled chips put dark page-text on dark display wells (silver-signal) → ~1.2:1 contrast.
3. All four Play visualizers flicker/glitch/lag because the snapshot queue is
   consumed-and-dropped on every view rebuild with no retained last snapshot.
User also requires all four visualizer styles retained, working, and carrying the
graphics upgrade, and that these defect classes can never silently return.

## Goals
- Opaque, contrast-safe, centralized hover tooltip used by every inert widget.
- Contrast-checked display-well inks derived per theme (no CSS-schema change).
- Flicker-free, monotonic-time visualizer via retained last snapshot.
- All four styles present/selectable/distinct/upgraded.
- Regression guards: WCAG unit tests, Palette invariants, native hover/pixel contrast,
  native flicker burst, four-pill/switch + per-style distinctness.

## Non-goals / anti-goals
- No new CSS tokens (45-token contract preserved); no per-theme special-casing.
- No removal/rename of visualizer styles; no DSP/param/vendor edits.
- No change to queue lifetimes / audio thread ownership.

## Approaches (considered / picked)
- Tooltip: (a) shared `hint_tooltip()` helper [picked]; (b) per-site `.style` (duplication);
  (c) fixed hint bar (changes UX).
- Contrast: (a) derived `display_text`/`display_muted` inks + WCAG tests [picked];
  (b) recolor silver CSS only; (c) new CSS tokens (breaks contract).
- Flicker: (a) retain last snapshot in `UiState` [picked]; (b) throttle redraws (masks,
  doesn't fix blank frames); (c) raise worker rate (wastes CPU, still gaps).

## Decisions (the how)
- `widgets::hint_tooltip(p, content, label) -> Element`:
  `tooltip(content, container(mono(label,11,p.text)).padding([4,8]), Position::Top)`
  `.style(|_| box_style(p.panel, p.border, 6))`. Refactor knob_observed/toggle/field_observed/wheel.
- `Palette::from_theme` derives:
  - `display_text`: first of `[text, selection_text, 0xF5F7FAFF, 0x101418FF]` with WCAG ≥4.5 vs `display`.
  - `display_muted`: first of `[muted, disabled, 0x3A4550FF, 0xC9D2D8FF]` with WCAG ≥3.0 vs `display`.
  - helper `readable_on_display(p, preferred)`: preferred if ≥4.5 else `display_text`.
  Replace well-text: shell Init(167), widgets field value(202), pages Play label row(428-438),
  shell search(186,222)→display_muted, widgets meter L/R + NO SIGNAL(336-340)→display_muted.
- `UiState.last_visual: Option<VisualSnapshot>` (Default None); `pages::play` and
  `visual_element` take `&mut UiState`; `visual_element` retains newest then clones retained.
  Single caller `editor.rs:735` passes `&mut self.ui`.
- WCAG contrast helper in `theme/palette.rs` (sRGB→linear luminance ratio).

## Verification
- `cargo test --locked` and `--features standalone` (adds contrast + invariant + retain tests).
- `gui-review/native-visual-fix.py` 40/40 + four-pill/switch + per-style distinctness.
- `gui-review/native-hover-contrast.py` (new): hover knob+MASTER on silver/ivory; assert
  tooltip opaque + tooltip/Init pixel contrast ≥4.5.
- `gui-review/native-flicker.py` (new): burst frames idle + hovering; assert no blank frame,
  bounded frame-to-frame change.
- `gui-review/native-input-lifecycle.py` 15/15.
- Rebuild/re-stage/re-validate 4 `--locked` artifacts; playback gate stays PRE-EXISTING FAIL.
- Refresh MANIFEST hashes + docs/gui-progress.md + ledger; commit locally, no push.