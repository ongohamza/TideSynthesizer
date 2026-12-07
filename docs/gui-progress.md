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

## Prompt 02 — CSS themes and ten native scenes

**Status: DONE** (acceptance gate met; work left uncommitted per the prompt-02 no-commit rule).

### What was added

- `src/editor/theme/` — the typed theme system:
  - `tokens.rs` — single-source metadata for the 45 tokens (4 metadata, 18 hex
    colors, 14 px lengths, 3 unit intervals, 4 enum identifiers, 2 quoted font
    enums) with schema bounds; `builtin/theme-schema.json` copied from the pack.
  - `compile.rs` — strict Lightning CSS (`=1.0.0-alpha.72`, default-features
    off) compiler: bounded 64 KiB UTF-8 read, recovery off, exactly one
    top-level `:root` rule verified through the library's own serialization,
    custom-property-only declarations, no duplicates/`!important`/functions/
    URLs/unknown tokens, 128-declaration cap, finite in-bounds numbers, scene
    enum. Optional tokens resolve from the declared scene's built-in, never a
    previous theme. Owned immutable `CompiledTheme`.
  - `export.rs` — canonical 45-line `:root` CSS with library string escaping;
    round-trips to identical tokens under the same strict rules.
  - `store.rs` — `AppearancePrefs` (serde) at `$XDG_CONFIG_HOME/tide/appearance.json`,
    atomic temp+rename writes, bounded theme reads, user-theme scan.
  - `palette.rs` — `Palette` (Copy) derived from a `CompiledTheme`; every widget
    reads colors/sizes from it instead of constants.
  - `builtin/*.css` — the ten starter files, byte-identical (sha256 verified).
- `src/editor/layout.rs` — `SceneLayout` per scene: browser placement (top strip /
  left sidebar / right sidebar) + SYNTH arrangement; ten distinct layouts
  matching the reference images, with a distinctness test.
- `src/editor/model.rs` — `Quality`, `ThemeOrigin`, `ThemeDraft` (live
  text-editor buffer + preview + diagnostics + revision), extended
  `AppearanceAction` (9 theme actions), `ThemeIo` worker results tagged with
  generation + revision; `UiState` now carries palette, committed theme,
  committed source/origin, draft, user-theme cache, generation, pointer-held key.
- `src/editor/shell.rs` — Settings theme workspace: scene pills (wrapped 5+5),
  built-in + user theme pills, visualizer style, quality, reduced motion,
  animation pause, editable CSS (`iced` `TextEditor`), readable diagnostics,
  Apply / Revert / Reset Built-in / Import / Save / Save As / Export. Browser
  renders as top strip or side sidebar per scene. Header scene numbers follow
  the manifest (01..10).
- `src/editor/editor.rs` — `update` returns `Task`; 150 ms draft debounce on a
  worker thread; rfd `AsyncFileDialog` through `Task::perform`; theme file IO and
  preference writes on worker threads; late results ignored by generation/
  revision; committed / draft / last-valid-preview distinct with `preview_source`;
  scene switch releases a pointer-owned key only; `load_appearance` at boot;
  `TIDE_CAPTURE_SCENE`/`TIDE_CAPTURE_PAGE` capture hooks (standalone).
- Widgets/keyboard/scope/fixture now take `&Palette`; `design.rs` trimmed to
  non-token anchors.

### Dependencies

Added: `lightningcss =1.0.0-alpha.72` (default-features=false), `rfd =0.17.2`
(default-features=false, xdg-portal), `serde 1.0.229` (derive), `serde_json
1.0.154`. nice-plug / iced / wgpu / cpal versions unchanged; lock resolved once.

### Working / inert

- Working: scene switch (ten scenes, distinct layouts + palettes), theme import /
  edit / live preview / Apply / Revert / Reset Built-in / Save / Save As /
  Export, appearance persistence (scene, visualizer, quality, motion, pause,
  committed theme), visualizer/quality/motion preferences, browser sidebar vs
  strip, keyboard on/off/glides, navigation, Settings.
- Inert: every musical knob/field/toggle/wheel, preset arrows/favorite/rows,
  browser categories/search, MASTER, MOD rows, ARP settings (unchanged from
  prompt 01; spy-boundary tests prove appearance ops emit no gestures).

### Commands / results

- `cargo test --lib --locked` → 24/24 PASS (7 prompt-01 + 9 theme + 6 new:
  appearance/theme message drive leaves boundary untouched and params unchanged,
  stale revision/generation ignored, broken draft atomic, apply/revert,
  scene-switch key release, cancelled dialog no-op).
- `cargo build --release --locked` linux lib + standalone bin → EXIT 0.
- `cargo build --release --locked` windows-gnu lib + standalone bin → EXIT 0.
- `cargo build --release --locked --features preview --bin tide-preview` → EXIT 0.
- Headless preview: 120 captures (10 scenes × 6 pages × 1280×800 + 960×600) in
  `gui-review/shots/scenes/`, all inspected: no clipping/overlap, keyboard and
  settings reachable at both sizes, scene pills wrapped at small bounds.
- Native: `gui-review/native-scene-shots.py` (private Xvfb via `quiet_display.py`,
  ImageMagick `import -window root`) → `gui-review/shots/native-scenes/*.png`,
  ten 1280×800 native window screenshots, one per scene.

### Honest runtime limitations

- rfd dialogs need a portal/X11 session; the headless preview cannot exercise
  them, so dialog paths are covered by unit tests (cancelled dialog changes
  nothing) and the explicit path-entry loader, not a portal test.
- Theme save/export write through the same atomic path as preferences; a failed
  write retains the previous file and UI state (tested).
- Visualizer styles/quality/reduced-motion/animation-pause persist now and render
  fully in prompt 03; the Play fixture stays explicitly unconnected.

### Next prompt

03 — audio-reactive visualizer + keyboard lifecycle hardening (only when the user advances).

## Prompt 03 — Keyboard and Play visualizer

**Status: DONE** (acceptance gate met; committed).

### What was added

- `src/editor/visual/` — the Play visualizer stack:
  - `notes.rs` — bounded 256-entry rtrb keyboard lane (`NoteProducer`/`NoteConsumer`/
    `CancelState`): one GUI producer, one audio consumer, ≤64 popped events per
    callback, independent atomic UI-origin cancellation generation + audio
    acknowledgement. `drain_into` is allocation-free for the audio callback;
    `drain` (Vec) for tests/teardown. Stale-generation events are discarded so a
    lost release cannot release a newer note.
  - `observer.rs` — output observer: `PcmTap` (256-frame accumulator, 64-entry
    rtrb ring, ≤2048 frames + ≤8 chunks per callback, contiguous final window on
    oversized blocks, drop-and-stop on full queue), `PcmConsumer`, `PcmChunk`
    (inline arrays, no heap in messages). `tap_mono` for the mono-duplicated
    engine; `tap` for true stereo (isolation proofs). Gated by editor visibility.
  - `analysis.rs` — rustfft 2048 plan + `process_with_scratch`, periodic Hann,
    128 log bands (20 Hz…min(20 k, nyq)), 256 scope points, real RMS/peak/low/
    mid/high/centroid, correlation validity (undefined in silence), NaN sanitized
    + sticky `pending_invalid`, 20 ms/250 ms attack/release smoothing seeded on
    first snapshot, `SnapshotQueue` (4-entry, drop-when-full, consume keeps newest).
  - `styles.rs` — `VisualStyle` (4 ids/branches), `VisualUniforms` (packed Pod,
    repr(C) with WGSL vec3 16-byte alignment padding, 192 bytes).
  - `shader.rs` — `VisualPrimitive`/`VisualPipeline`, one bounded WGSL program
    with four branches (Spectral Flow ribbons, Fragment Field shards, Signal Lab
    spectrum+waveform, Aurora Rings rings), renderer-owned Device/Queue/RenderPass.
  - `widget.rs` — `VisualProgram` (consumes newest snapshot at view-build), Canvas
    `FallbackCanvas` (truthful static spectrum), `visual_element`.
  - `isolation_tests.rs` — 9 proofs: capture on/off identical PCM, frozen worker
    fills+drops without waiting, one-sample callbacks → contiguous FFT windows,
    stale note-off doesn't release newer, UI+host same pitch/channel, glissando
    full-queue loses release then recovers, device restart with pointer down
    invalidates token, two instances no crosstalk, snapshot queue newest.
- `src/editor.rs` — `Panel` gains `note_producer`/`note_cancel`/`snapshots`/
  `shader_ok`/`fixture`; keyboard On/Off/Glide use UI-owned tokens through the
  bounded lane; `release_pointer_key` invalidates on failed push; `Drop` releases
  the pointer key; `apply_capture_env` reads `TIDE_CAPTURE_SCENE`/`PAGE`/`STYLE`/
  `FIXTURE`; `apply_capture_fixture` publishes a deterministic snapshot;
  `Message::Poll` republishes the fixture for stable captures.
- `src/editor/model.rs` — `UiState.pointer_held_token` (UI note token per press).
- `src/lib.rs` — `Tide` gains `note_consumer`/`note_producer_slot`/`note_cancel`/
  `pcm_tap`/`worker`/`snapshots`; lane+tap+worker created in `default` (non-audio
  owner); `process` drains the lane (allocation-free) and taps the final output
  gated by `editor.is_open()`; `AnalysisWorker` thread drains PCM → FFT → publish
  → `notifier.notify()`; `Drop` joins the worker. Removed the old mpsc
  `KeyboardNote` transport.
- `Cargo.toml` — `iced_widget =0.14.2` (default-features off, `wgpu`+`canvas`),
  `rtrb =0.4.1`, `rustfft =6.4.1`, `bytemuck` (derive). Lock re-resolved offline
  (walkdir/winapi-util downgraded to registry-cache versions; nice-plug/iced/wgpu/
  cpal unchanged).
- `gui-review/native-play-styles.py` — captures the four Play styles under a
  private Xvfb with `TIDE_CAPTURE_FIXTURE`, isolating `XDG_CONFIG_HOME`.

### Working / inert

- Working: onscreen keyboard (24 keys, on/off/glides) through the bounded lane
  with UI-owned tokens and cancellation; Play visualizer (four styles) reacting
  to real output via the analysis worker; quality/motion/reduced-motion/pause
  preferences; deterministic fixture captures.
- Inert: every musical knob/field/toggle/wheel, MASTER, MOD rows, ARP settings,
  preset arrows/favorite/rows, browser categories/search (unchanged from prompt
  02; spy-boundary tests prove appearance/keyboard ops emit no parameter gestures).

### Commands / results

- `cargo test --lib --locked` → 49/49 PASS (24 prompt-01/02 + 25 prompt-03:
  notes lane, observer, analysis, styles, isolation proofs).
- `cargo build --locked --features standalone --bin tide` linux → EXIT 0.
- `cargo build --locked --features preview --bin tide-preview` linux → EXIT 0.
- `cargo check --locked --target x86_64-pc-windows-gnu --lib --bin tide
  --bin tide-preview --features preview,standalone` → EXIT 0.
- Headless preview: 120 captures (10 scenes × 6 pages × 1280×800 + 960×600) in
  `gui-review/shots/scenes/`; Play page renders the visualizer at both sizes.
- Native: `gui-review/native-play-styles.py` (private Xvfb via `quiet_display.py`,
  ImageMagick `import -window root`) → `gui-review/shots/native-play/*.png`, four
  1280×800 native window screenshots (one per style) with the sine fixture, all
  inspected: Spectral Flow ribbons, Fragment Field shards, Signal Lab waveform,
  Aurora Rings rings.

### Honest runtime limitations

- The live worker publishes from real audio; the deterministic fixture
  (`TIDE_CAPTURE_FIXTURE`) is a labelled development aid republished on each poll
  so captures/assertions have a stable source without a live host. It is never an
  automatic live fallback.
- The output tap is gated by `editor.is_open()`; a hidden/closed editor stops
  demanding capture (the tap only copies; audio is never affected).
- rfd dialogs and portal/X11 session limits are unchanged from prompt 02.
- Inherited pre-existing audio failures (playback partial/sum, smoother/filter
  errors) are recorded separately in `docs/gui-known-audio-defects.md` and were
  not repaired here.

### Next prompt

04 — (only when the user advances).

## Prompt 04 — Working standalone audio settings

**Status: DONE** (acceptance gate met; committed).

### What was added

- Vendor controller seam (`vendor/nice-plug/src/wrapper/standalone/controller.rs`, standalone+editor
  gated so CLAP never sees device APIs):
  - `BackendId`/`BackendInfo`/`DeviceInfo`/`BufferOption`/`AudioCapabilities`/`AudioDraft`/
    `BufferRequest`/`ActiveConfig`/`ObservedFrames`/`ObservedCounters` (atomic record + min/max CAS,
    reset per stream generation)/`AudioPhase`/`StreamState`/`AudioStatus`/`AudioRequest`/`AudioControl`
    (bounded request channel + immutable status snapshot) + `OnceLock` controller registry.
  - `BackendFactory` seam with `CpalFactory` (real host/device/rate/buffer/channel enumeration through
    the locked CPAL; validate; rebuild), `JackFactory`, `DummyFactory`.
  - `AudioManager` thread (non-audio owner): Refresh/Apply/RevertDraft/Shutdown; Apply state machine
    validate -> Applying (overlapping-Apply guard) -> stop+join audio -> update buffer config ->
    reactivate existing engine off-audio -> rebuild+replace backend -> restart stream -> publish;
    rollback to the last working config on failure; No-Audio/Failed states with truthful errors.
- Vendor wrapper primitives (`wrapper.rs`): type-erased `AnyBackend` + `IntoAnyBackend`; mutable
  `buffer_config` (Mutex); `audio_stop`/`audio_terminate`/`audio_thread`/`observed`; `spawn_audio_thread`/
  `restart_audio`/`stop_audio`/`join_audio`/`update_buffer_config`/`reactivate_plugin` (activate+reset+
  smoothers)/`replace_backend`/`observed`/`set_observed`. CPAL backend records actual callback frame
  counts (`ObservedCounters`) and supports Automatic buffer (`period_size == 0` => `BufferSize::Default`)
  plus a preferred channel count.
- Root `src/audio_settings.rs` (standalone-only): `AudioSettingsUi` (UI-owned draft + op ids + status
  poll; draft becomes active only on manager success; superseded responses ignored by op-id).
- `src/editor.rs`/`shell.rs`/`model.rs`: Settings AUDIO panel with real backend/device/channel/rate/
  buffer pills, Apply/Revert/Refresh, phase/stream/active/requested/observed-frame-range/buffer-duration
  (not round-trip latency)/error/note readouts; Apply cancels UI-owned audition notes through the bounded
  generation path and stops accepting new ones while Applying; CLAP builds show the host-managed message
  plus safely observed values only (no enumeration, no CPAL stream).
- `src/lib.rs`: `rate_epoch` shared with the analysis worker and editor; `activate` bumps the epoch,
  invalidates UI note generations and restarts the output observer on a rate change; the worker resets
  its analyzer window/rate on epoch change; boot wires `panel.audio` + observed rate.
- `Cargo.toml`: `standalone-asio = ["standalone", "nice-plug/standalone-asio"]` (Windows standalone only).
- `src/audio_settings_tests.rs`: 9 fake-adapter lifecycle tests (refresh lists real capabilities; dummy
  apply reaches Active/Running; failing open reports No-Audio not Playing; rollback restores the last
  working config and reports it; overlapping-Apply guard + rapid applies stay consistent; shutdown during
  open joins cleanly; UI draft reverts from active; observed counters + buffer duration honest; CLAP
  boundary).
- `gui-review/native-audio-settings.py`: native standalone captures under a private Xvfb (restores
  `XDG_RUNTIME_DIR` for the PipeWire/ALSA daemons) with stderr logs proving the initialized backend.

### Working / inert

- Working: standalone backend/device/channel/rate/buffer selection + Apply/Revert/Refresh with honest
  negotiation and recovery; observed callback-frame range + buffer duration; keyboard/Play survive
  accepted device changes and no-device errors; CLAP host-managed audio message.
- Inert: every musical knob/field/toggle/wheel, MASTER, MOD rows, ARP settings, presets, browser
  (unchanged); synth/effect plan deferred; no DSP changes.

### Commands / results

- `cargo test --lib --locked` (CLAP) → 49/49 PASS; `cargo test --lib --locked --features standalone` →
  58/58 PASS (49 + 9 fake-adapter lifecycle tests).
- Separate `--locked` invocations: win lib EXIT 0; win standalone bin EXIT 0; linux lib EXIT 0; linux
  standalone bin EXIT 0. CLAP lib dependency tree contains no `cpal`; the standalone tree does.
- CLAP validators: linux `clap-validator validate libtide.so` → 44 run / 36 passed / 0 failed / 8
  skipped; Wine `clap-validator.exe validate tide.dll` → 44 run / 35 passed / 0 failed / 9 skipped.
- Native (private Xvfb, `XDG_RUNTIME_DIR=/run/user/1000`): `--backend pipe-wire` and `--backend alsa`
  initialize and run (observed 512-frame callbacks); `--backend dummy` runs. Captures in
  `gui-review/shots/native-audio/{pipe-wire,alsa}-settings.png` show the real AUDIO panel.
- ASIO: **BLOCKED/NOT RUN** — `cargo build --features standalone-asio` fails in `asio-sys 0.4.0`
  (generated bindings `offset_of!(AsioDrivers, connID) - 12` out of bounds; MinGW `asio-link/helpers.hpp`
  warnings). libclang is present but no ASIO SDK headers are installed. WASAPI and the rest continue.

### Honest runtime limitations

- The fake-adapter tests establish control behavior, not hardware support; physical Windows WASAPI/ASIO
  runtime checks are NOT RUN (no native Windows machine here). Wine validates compatibility only.
- ALSA on this host routes through the ALSA-PipeWire bridge (`pcm_dmix` slave error is logged by the
  bridge but the backend still runs); native PipeWire and ALSA are listed distinctly.
- Buffer duration is `1000 * frames / actual_sample_rate`, explicitly not round-trip latency; a
  successful 128-frame request does not prove actual callbacks are 128 (observed range is shown).
- Inherited pre-existing audio failures (playback partial/sum, smoother/filter) remain deferred and
  recorded in `docs/gui-known-audio-defects.md`.

### Next prompt

05 — polish, verification and GUI preview builds (only when the user advances).

## Prompt 05 — Polish, verification and GUI preview builds

**Status: DONE** (verification + honest builds; working tree left uncommitted per the prompt's
"no commit" instruction — the user commits when advancing).

### What was verified / fixed

- **Inventory + scope audit**: all controls/pages present; every scene composes the same components;
  view actions correctly typed; zero GUI musical parameter gesture/setter events (`ParamSetter` only in
  `boundary.rs`, `Message::Poke(_) => {}`); the original 30 host IDs/state schema unchanged since
  `57eb91e`; appearance/audio settings cause no patch dirty/change events; diff vs `534cc05` entirely in
  authorized UI/note/observer/device scope; vendor diff vs `nice-plug-0.4.2` is only the standalone
  wrapper + `controller.rs`.
- **Visual pass**: demo video `gui-review/shots/native-demo/tide-demo.mp4` (live note holds, style
  changes, live scene re-theme); capture matrix `gui-review/native-matrix.py` (12 cases) with genuine
  100/125/150/200% density scaling via `Xft.dpi` (baseview derives scale from `Xft.dpi/96`; the iced
  user-zoom factor only enlarges the logical viewport) and a 960x600 small layout fitted by
  `gui-review/tiny_wm.py` (bare Xvfb has no WM). Source-loss Play shows the NO SIGNAL meter with no
  flashing placeholder; reduced-motion Play captured.
- **Input & lifecycle** (`gui-review/native-input-lifecycle.py`, 15/15 PASS, stable across runs):
  mouse note on/off, glissando, release outside the window, scene change / device Apply while a key is
  held, text editing plays no notes, theme pick/revert/reset/save-as-cancel/invalid-rollback round-trip,
  appearance prefs persistence, close/reopen with a held key, fresh start on Play.
  - **Fixed a stuck-note bug**: the canvas painted held notes from the shared `active_keys` set but the
    iced redraw after a release ran before the audio thread drained the note lane, so the accent stayed
    lit. Fix: `process()` calls `notifier.notify()` after draining the lane, and `keyboard.rs` adds a
    capture-loss reconciliation (`release_if_idle`) that drops a held key when the cursor is gone.
- **RT boundaries**: two real defects fixed in the live output-observer path —
  (1) `PcmTap::set_demanded` was never raised at runtime, so the shipped Play visualizer only animated
  from `TIDE_CAPTURE_FIXTURE`; the demand flag now tracks `editor.is_open()` each callback (hidden/closed
  editor stops demanding capture). (2) the analysis worker fed `analyzer.push` in `HOP`=512 steps *per
  256-sample chunk*, so the loop never ran and no live snapshots were published; it now accumulates
  chunks across a bounded worker-thread buffer and feeds whole HOP windows. Live Play now reacts to real
  audio (idle->held bright-pixel 11238->23325). Measured audio-tap overhead (opt-in `TIDE_RT_TRACE`,
  dummy backend @48k/512): whole-callback + observer section ~6-10 us per 10.67 ms budget (~0.05-0.09%);
  the tap is allocation-free and `capture_on_off_yields_identical_pcm` proves it never alters audio.
  Unit coverage: 9 isolation tests (frozen worker, saturated queue, two instances, device restart with
  pointer down, stale note-off, UI+host coexistence, contiguous FFT windows, snapshot queue).

### Builds + validators (gui-review/builds/, MANIFEST.md)

- Four separate `--locked` release builds, all EXIT 0, 12 pre-existing warnings each (no new):
  linux CLAP lib, linux standalone bin, win CLAP lib, win standalone bin. CLAP artifacts staged
  immediately after their pure `--lib` invocation (before the standalone build) to preserve provenance.
- SHA-256 + exact commands + isolation evidence + licenses + dirty-state manifest + open-Play/theme/
  audio instructions: `gui-review/builds/MANIFEST.md`.
- Feature isolation: CLAP lib tree has 0 cpal audio symbols; standalone trees carry cpal.
- Validators: linux `clap-validator validate libtide.so` 44/36 passed/0 failed/8 skipped; Wine
  `clap-validator.exe validate tide.dll` 44/35 passed/0 failed/9 skipped.
- Playback gate (`checks/playback.c` probe under Wine+Xvfb): line 278 `partial[2]/sum < .01` =>
  **PRE-EXISTING FAIL** (smoother-at-block-rate, unchanged; `docs/gui-known-audio-defects.md`).
- ASIO (optional, labelled separately): **NOT RUN/BLOCKED** — `asio-sys 0.4.0` build fails
  (`offset_of!(AsioDrivers, connID) - 12` out of bounds; `asio-link/helpers.hpp: not a directory`);
  libclang present, no ASIO SDK headers, `CPAL_ASIO_DIR` unset. No artifact staged.
- `latest/` baseline snapshot and existing audit outputs untouched; nothing installed over a user plugin.

### Working / inert / deferred

- Working: ten scenes, CSS appearance system (pick/revert/reset/save-as/export/import with bounded IO +
  diagnostics), four audio-reactive Play styles driven by real output, onscreen keyboard (press/glide/
  release + capture-loss recovery), standalone audio settings, appearance persistence.
- Inert: every musical knob/field/toggle/wheel, MASTER, MOD rows, ARP settings, presets, browser.
- Deferred (recorded, not cleared): inherited audio defects (`docs/gui-known-audio-defects.md`); ASIO
  runtime; physical Windows WASAPI/ASIO/embedded-editor checks (Wine validates compatibility only).

### Visualizer fix (post user review)

User reported: visualizers barely visible on light themes, lacking detail, and Aurora
Rings not responding with a bar-slab over them. Root causes found and fixed (visual
module only; DSP/params/vendor/queues untouched):
- **Color space**: uniforms fed sRGB bytes into a linear-workflow `Rgba8UnormSrgb`
  surface, washing dark themes to slate and clipping light themes to white. Now
  sRGB-decoded to linear; dark themes keep additive glow, light themes use saturated-ink
  alpha-over (luminance-gated) so ribbons stay legible on near-white backgrounds.
- **Only 16 of 128 bands uploaded** froze every style above ~45 Hz. Now all 128 bands +
  128 real mono scope points uploaded (`array<vec4<f32>,32>` each); `band()`/`scope()`
  index them correctly. Signal Lab draws the REAL waveform (was a synthetic sine).
- **Aurora terrain was a solid bar-slab** over stretched ellipses. Now circular
  (aspect-corrected) rings driven by real rms/bands/centroid + a restrained bottom ridge.
- **Dead uniforms wired**: quality ceilings (Eco/Balanced/High now differ), animation
  pause (freezes geometry, levels live), reduced motion (~10% drift, frozen particles),
  invalid-source desaturation. Fallback canvas gained real waveform + a visible
  `CANVAS FALLBACK` label.
- Added WGSL naga parse/validate + headless pipeline-creation tests (a dropped `@vertex`
  once caused a runtime entry-point panic; now guarded).

Verification: `gui-review/native-visual-fix.py` 40/40 (4 styles x {Midnight, Ivory, Silver}
x {idle, held}: exact theme bg, audio response, light-theme ink contrast, ring
circularity; plus reduced/pause/Eco/High). Input/lifecycle 15/15. Tests 52/52 CLAP,
61/61 standalone. Captures in `gui-review/shots/native-visual-fix/`.

### Next boundary

The user supplies the audio-engine/effect plan later. Knobs stay inert; the old 21-stage roadmap is not
re-entered.

### Tooltip / contrast / flicker fix (post user review 2)

- Hover hints were bare transparent text over other controls: added shared
  `widgets::hint_tooltip()` (opaque panel chip + border + padding + contrast-safe text),
  used by knob/toggle/field/wheel so future widgets inherit readable styling.
- Dark-on-dark display-well text (silver Init/field/Play labels; ivory search/NO SIGNAL):
  derived `Palette.display_text`/`display_muted` inks picked by WCAG contrast against the
  well (no CSS-schema change); applied to all well text. WCAG unit tests over all 10 themes.
- Visualizer flicker/glitch/lag: the snapshot queue was consumed-and-dropped on every view
  rebuild with no retained frame; empty-queue rebuilds rendered blank. Added
  `UiState.last_visual` (RefCell) retained across rebuilds; motion time monotonic.
- All four styles retained/selectable/distinct (native-style-switch 4/4).
- Regressions: native-hover-contrast 2/2, native-flicker 2/2, native-style-switch 4/4,
  native-visual-fix 40/40, input-lifecycle 15/15; tests 55/55 CLAP + 64/64 standalone.
- Re-staged 4 artifacts; validators linux 44/36/0/8, Wine 44/35/0/9; playback gate unchanged.
