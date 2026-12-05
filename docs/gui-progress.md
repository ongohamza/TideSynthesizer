# Tide GUI progress

One record per prompt so a fresh session can resume. Updated after each prompt.

## Prompt 01 — GUI shell and inert controls

**Status: DONE** (acceptance gate met; see below).

### Baseline

- Repo `/home/zephyradmin/Desktop/Tide`, branch `master`, HEAD `9cb97f0`
  ("Add DSP stage modules and typed editor parameter bindings"). Tree clean at
  start; the audit's "dirty tree" was committed as `9cb97f0` on 2026-12-04.
- Handoff pack `Tide_GUI_Only_Qwen` verified 46/46 SHA256 OK.
- Baseline manifest + copies of touched inputs: `gui-review/baseline-src/`
  (HEAD, git status, src sha256, vendor hashes).
- Baseline builds: linux lib/bin + win lib/bin, all `--locked` release, EXIT=0,
  8 dead-code warnings (pre-existing). Artifacts bit-identical to staged `dist/`.
- Baseline `checks/audio.rs`: 5/5 PASS. `checks/param_probe.c`: PARAM_COUNT 30.
- Baseline GUI screenshot: headless preview `gui-review/baseline-preview/editor.png`
  and native standalone window under private Xvfb
  `gui-review/shots/baseline-native-window.png` (712×580, dummy backend).
- Baseline playback gate: **PRE-EXISTING FAIL** `checks/playback.c` line 278
  (`partial[2]/sum < .01`), reproduced via `gui-review/repro-playback.py` under
  Wine + private Xvfb. Kept as-is; not fixed (see `docs/gui-known-audio-defects.md`).

### Current prompt edits

Editor refactored into presentation-only modules under `src/editor/`:

- `model.rs` — typed `Page` (Play default), `SceneId` (MidnightMatrix default),
  `PanelId`, `VisualizerStyle`, `UiState`, and explicit `NavigationAction`,
  `AppearanceAction`, `AudioSettingsAction`, `KeyboardAction` enums.
- `catalog.rs` — render-only `ControlId` for every musical control (original five +
  MASTER observed, plus all new placeholders), labels/units/static readouts,
  `inert() == true`. No setter-capable parameter references.
- `boundary.rs` — `ParamBoundary` trait (the single GUI→host mutation seam),
  `HostBoundary` (wraps `GuiContext::param_setter`, resolves only the original five),
  `NullBoundary`. The view never drives it in prompt 01.
- `keyboard.rs` — the original 24-key mouse keyboard, same key map and hit-testing,
  now publishing `Message::Keyboard` (On/Off/Glide) forwarded to the established
  note transport; added `Glide` so a drag off a key releases it (no stuck notes).
- `widgets.rs` — shared inert knob/toggle/field/wheel/meter/tab/pill renderers
  (tooltip-only, no press/drag/wheel handlers), Midnight Matrix palette.
- `design.rs` — Midnight Matrix tokens + layout anchors.
- `shell.rs` — header (scene, preset display, inert arrows/favorite, observed MASTER,
  idle L/R "NO SIGNAL" meters), nav strip (PLAY immediately left of SYNTH, exclusive
  active tab), preset browser (presentation-only), footer (Settings gear, honest
  readouts, single "SOUND CONTROLS INACTIVE" notice), Settings page
  (Appearance/Audio/Engine-future).
- `pages.rs` — PLAY (dominant static fixture + style pills + macro strip), SYNTH
  (paired OSC A/B, FILTER, ENV 1, LFO 1, CHORUS/DELAY/REVERB, macros), FX, MOD
  (eight disabled rows), ARP.
- `bank_scope.rs`, `play_fixture.rs` — read-only static canvas fixtures.
- `editor.rs` — `Panel` (controls + boundary + note transport + `UiState`),
  `Message` enum, 1280×800 preferred size, headless preview over all six pages.
- `lib.rs` — editor boot wires `HostBoundary`; `ResizeHint::resizable()` with
  960×600 logical minimum.

Removed the original five GUI setter/gesture paths (`Message::Adjust`,
`Message::Preset` pick-list) without deleting their host params. No new audio
parameters registered.

### Dependency versions / features

Unchanged: nice-plug =0.4.2 (vendored, `[patch.crates-io]`), nice-plug-iced =0.5.0,
iced 0.14 family, wgpu 27. No new dependencies added in prompt 01.

### Working / inert

- Working: page navigation (PLAY/SYNTH/FX/MOD/ARP), Settings open/close, scrolling,
  scene + visualizer-style + reduced-motion appearance preferences, onscreen piano
  keyboard (note-on/off/glides through the existing transport), window resize.
- Inert: every musical knob/field/toggle/wheel, preset prev/next/favorite/rows,
  browser search/categories/info, MASTER, pitch/mod wheels, MOD rows, ARP settings.
  Pointer drag/click/wheel/reset/entry change nothing and emit no gesture.

### Commands / results

- `cargo build --release --locked --target x86_64-unknown-linux-gnu --lib` → EXIT 0
- `cargo build --release --locked --target x86_64-unknown-linux-gnu --features standalone --bin tide` → EXIT 0
- `cargo build --release --locked --target x86_64-pc-windows-gnu --lib` → EXIT 0
- `cargo build --release --locked --target x86_64-pc-windows-gnu --features standalone --bin tide` → EXIT 0
- `cargo build --release --locked --target x86_64-unknown-linux-gnu --features preview --bin tide-preview` → EXIT 0
- `cargo test --lib --locked` → 7/7 PASS (spy boundary zero-call across every
  Message variant incl. Poke on all ControlIds; 30-param inventory order; params
  unchanged after full drive; keyboard on/off/outside-release; keyboard→transport;
  view no-mutate; catalog coverage).
- `rustc --test checks/audio.rs` → 5/5 PASS.
- `param_probe` post-build: PARAM_COUNT 30, hash ids/ranges/defaults identical to
  baseline (`gui-review/post-param-probe.txt` vs `baseline-param-probe.txt`).
- Playback gate: PRE-EXISTING FAIL line 278 (unchanged).

### Screenshots

- `gui-review/shots/preview/{play,synth,fx,mod,arp,settings}.png` (1280×800 headless)
  and `*-960x600.png` (small minimum bounds). The preview renders every page at both
  sizes so text-overflow/clipping regressions are caught at small bounds.
- `gui-review/shots/native-new-window.png` (native standalone window, 1280×800,
  private Xvfb, dummy backend) — opens on PLAY.
- Baseline: `gui-review/baseline-preview/editor.png`,
  `gui-review/shots/baseline-native-window.png`.

### Post-gate fix (user-reported)

Settings AUDIO/ENGINE long lines painted over the rows beneath them because iced
`Text` does not wrap. Added `widgets::note()` (mono + `width(Fill)` + line height)
and used it for every long explanatory line; added a gap after the PRESET BROWSER
label. Committed as `e0dff17`. All twelve captures (six pages × two sizes) inspected
clean; `cargo test --lib` 7/7; four builds EXIT=0.

### Observed platform / hardware

Arch Linux, x86_64, rustc 1.100.1 (project-local toolchain), Vulkan/wgpu via
MESA (DRI3 info only under Xvfb), Wine 11.20-staging for the Windows probe.

### Unresolved blockers / pending

- Theme CSS editing/import/export: prompt 02.
- Real audio-reactive visualizer + keyboard lifecycle hardening: prompt 03.
- Standalone audio-device settings: prompt 04.
- Inherited audio defects: `docs/gui-known-audio-defects.md` (six items).

### Next prompt

02 — CSS themes and ten scenes (only when the user advances).