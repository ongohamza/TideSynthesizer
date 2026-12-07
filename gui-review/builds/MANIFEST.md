# Prompt 05 — GUI preview build manifest

Generated after the four `--locked` release builds + native/Wine validation.
Source checkpoint: `0884f6c` (Prompt 04) + uncommitted prompt-05 working tree
(see dirty-state manifest below). No commit made (prompt 05 instruction).

## Build commands (exact, each a separate invocation, `--locked`)

Cargo env for every command:
`RUSTUP_HOME=$PWD/work/toolchain CARGO_HOME=$PWD/work/cargo RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=$PWD/work/target`

1. Linux CLAP lib (pure `--lib`, staged BEFORE the standalone build):
   `cargo build --release --locked --lib`
   -> `work/target/release/libtide.so` -> staged `gui-review/builds/linux/clap/libtide.so`
2. Linux standalone bin:
   `cargo build --release --locked --bin tide --features standalone`
   -> `work/target/release/tide` -> staged `gui-review/builds/linux/standalone/tide`
3. Windows CLAP lib (pure `--lib`, staged BEFORE the standalone build):
   `cargo build --release --locked --target x86_64-pc-windows-gnu --lib`
   -> `work/target/x86_64-pc-windows-gnu/release/tide.dll` -> staged `gui-review/builds/windows/clap/tide.dll`
4. Windows standalone bin:
   `cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide --features standalone`
   -> `work/target/x86_64-pc-windows-gnu/release/tide.exe` -> staged `gui-review/builds/windows/standalone/tide.exe`

All four EXIT 0. 12 pre-existing warnings each (inherited DSP dead-code + 2 vendor
`nice-plug` unused-var); no new warnings introduced by prompt 05.

Re-staged after the visualizer fix (linear-light compositing, full 128-band + real
scope upload, circular Aurora rings, restrained terrain, real Signal Lab waveform,
light-theme ink legibility, quality/pause/reduced/invalid wired). Prior hashes
(pre-visual-fix) are recorded in the SDD ledger. Tests now 52/52 CLAP, 61/61 standalone
(incl. WGSL naga parse/validate + headless pipeline-creation guards). Native visual
matrix `gui-review/native-visual-fix.py` 40/40; input/lifecycle 15/15.

Re-staged after the tooltip/contrast/flicker fix: shared opaque `hint_tooltip`,
derived contrast-checked display-well inks (WCAG tests over all 10 themes), retained
last visual snapshot (flicker-free). New regressions: native-hover-contrast 2/2,
native-flicker 2/2, native-style-switch 4/4. Tests 55/55 CLAP, 64/64 standalone.

## Staged artifacts + SHA-256

| artifact | path | sha256 |
|---|---|---|
| Linux CLAP | gui-review/builds/linux/clap/libtide.so | cd9977254e434edcba221ea72cf2030804d1fa4a8569c009f1ad4adeaec8aa59 |
| Linux standalone | gui-review/builds/linux/standalone/tide | 769dbf2a399b00b24040a763e4c0540810742eb18bf47308e231cb8fad8c65ce |
| Windows CLAP | gui-review/builds/windows/clap/tide.dll | 320e18ae4d81f5023a55f5c469821cd77beeaebb6844aaaea82c85cd9e9ac21b |
| Windows standalone | gui-review/builds/windows/standalone/tide.exe | a0daa2e1f5a40d12ac02f79f91304cb3d9b6b788c6f574ad486300be24b46295 |

## Feature-isolation evidence (CLAP lib tree has NO cpal audio)

- Linux CLAP `libtide.so`: `nm -D | grep -cE 'cpal::|CpalStream|HostConfiguration|StreamConfig|DeviceId|play_stream|play_sound'` = 0.
- Windows CLAP `tide.dll`: same grep = 0 (the 60 `cpal` nm hits are skrifa/font-types
  `CpalMarker`/`CpalPalette` font-table symbols, not the cpal audio crate).
- Linux standalone `tide`: cpal audio symbols present (3507 string hits).
- Windows standalone `tide.exe`: cpal audio symbols present (29 nm hits).
=> the CLAP DLL/SO never links the standalone audio backend; the Settings page in a CLAP
host shows the host-managed message only.

## Validation harnesses (staged files, provenance preserved)

- Linux: `work/validator-linux/bin/clap-validator validate gui-review/builds/linux/clap/libtide.so`
  -> 44 tests run, 36 passed, 0 failed, 0 warnings, 8 skipped.
- Windows (Wine): `wine work/validator/bin/clap-validator.exe validate <staged tide.dll>`
  -> 44 tests run, 35 passed, 0 failed, 0 warnings, 9 skipped.
- Playback gate (checks/playback.c, rebuilt probe `work/gui-review-playback.exe`, run
  under Wine + private Xvfb against the staged Windows CLAP dll):
  `Playback check failed at line 278: partial[2] / sum < .01` -> **PRE-EXISTING FAIL**
  (smoother-at-block-rate; unchanged from the baseline; see docs/gui-known-audio-defects.md).
  Not fixed per contract.

## ASIO (optional, labelled separately) — NOT RUN / BLOCKED

`cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide --features standalone-asio`
fails inside `asio-sys 0.4.0`: generated bindings emit
`["Offset of field: AsioDrivers::connID"][offset_of!(AsioDrivers, connID) - 12usize]`
-> `index out of bounds: the length is 1 but the index is 4`, plus
`asio-link/helpers.hpp: not a directory`. libclang is present but no ASIO SDK headers are
installed and `CPAL_ASIO_DIR` is unset. No ASIO artifact is staged. This is a vendor/SDK
environment limitation, not a Tide source defect.

## Toolchain + pinned dependency versions

- rustc/cargo 1.100.1 (20ddd0171 2026-11-25 / 3acc79c0c 2026-11-05), targets
  x86_64-unknown-linux-gnu + x86_64-pc-windows-gnu (MinGW `x86_64-w64-mingw32-gcc`).
- nice-plug =0.4.2 (vendored, `[patch.crates-io]`), nice-plug-iced =0.5.0,
  iced_widget =0.14.2, wgpu 27.0.1, rtrb =0.4.1, rustfft =6.4.1, bytemuck 1.25.2,
  lightningcss =1.0.0-alpha.72, rfd =0.17.2, serde 1.0.229, serde_json 1.0.154.
- Vendored sources retained under `vendor/nice-plug` (pinned via `[patch.crates-io]`).

## Appearance assets / licenses

- Ten built-in scene themes: `src/editor/theme/builtin/*.css` (midnight-matrix,
  graphite-studio, ivory-console, amber-instrument, polar-precision, deep-current,
  copper-rack, violet-performance, slate-workbench, silver-signal) + `theme-schema.json`.
- Fonts: Barlow (Regular/Bold) + IBM Plex Mono, OFL licenses shipped at
  `src/editor/fonts/barlow-OFL.txt` and `src/editor/fonts/ibmplexmono-OFL.txt`.
- CLAP SDK license: `work/clap-sdk/LICENSE` (validator/build-time only).

## Source dirty-state manifest (vs 0884f6c, uncommitted)

Modified:
- `quiet_display.py` — `wine_display(..., xft_dpi=N)` seeds Xft.dpi for density captures.
- `src/editor.rs` — `TIDE_CAPTURE_REDUCED` capture aid.
- `src/editor/keyboard.rs` — capture-loss release reconciliation (`release_if_idle`).
- `src/editor/shell.rs` — silence the CLAP-path unused `audio` binding.
- `src/lib.rs` — note-lane redraw notify; tap demand tracks `editor.is_open()`; worker
  cross-chunk HOP accumulation; opt-in `TIDE_RT_TRACE` callback/observer timing.
- `gui-review/native-audio-settings.py`, `gui-review/native-scene-shots.py` — repoint BIN
  to `work/target/release/tide`.

Untracked (new):
- `gui-review/tiny_wm.py`, `gui-review/native-matrix.py`, `gui-review/native-demo-video.py`,
  `gui-review/native-input-lifecycle.py`, `gui-review/kb-press-test.py`,
  `gui-review/xtest*.py` — capture/verification harnesses.
- `gui-review/shots/native-{demo,input,matrix}/` — captures + demo video.
- `gui-review/builds/` — this manifest + staged artifacts.
- `gui-review/baseline-preview/`, `gui-review/baseline-src/` — baseline references.

## How to open Play / change theme / change audio

- Launch the standalone: `gui-review/builds/linux/standalone/tide` (or `tide.exe` on
  Windows). The editor opens on the **Play** page by default.
- Change scene/theme: footer gear (bottom-left) or the Play-page **APPEARANCE** button
  (top-right) -> Settings -> SCENE pills / THEME pills / CSS editor -> APPLY.
- Change audio (standalone only): Settings -> AUDIO panel -> backend/device/channel/rate/
  buffer pills -> APPLY. (CLAP builds show the host-managed message; no device enumeration.)
- Onscreen keyboard: the 24-key canvas at the bottom; mouse press/drag/release plays notes.
