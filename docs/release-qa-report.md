# Tide — Integrated QA + Release Candidate Report (Prompt 21)

Source revision: `c18fc4601cda3e22e84e18c5790189867272369d` (see `work/release-candidate/SOURCE_REVISION`).
Scope: all 21 DSP prompts. Production mode **Fast**. Protected transport built+tested; live
Protected selection partially integrated (honest limits below). **Not published/installed.**

## Build commands (locked, offline, vendored toolchain)
```
RUSTUP_HOME=$PWD/work/toolchain CARGO_HOME=$PWD/work/cargo RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=$PWD/work/target
# CLAP libs (no CPAL):
cargo build --release --locked --target x86_64-unknown-linux-gnu --lib
cargo build --release --locked --target x86_64-pc-windows-gnu --lib
# Standalone (CPAL behind feature):
cargo build --release --locked --target x86_64-unknown-linux-gnu --bin tide --features standalone
cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide --features standalone
# Protected helper (tested):
cargo build --release --locked --target x86_64-unknown-linux-gnu --bin tide-engine-worker --features protected-worker
cargo build --release --locked --target x86_64-pc-windows-gnu --bin tide-engine-worker --features protected-worker
```

## Test results (actual, this revision)
| Suite | Result |
|---|---|
| CLAP lib unit tests (`cargo test --lib --locked`) | **191/191 PASS** |
| Standalone unit tests (`--features standalone`) | **205/205 PASS** |
| Protected cross-process IPC (`--test protected_ipc`) | **3/3 PASS** (handshake+audible delivery, nonce/magic reject) |
| RT guard (no heap in callback/event path) | **17/17 PASS** |
| Linux clap-validator | **44 run, 36 pass, 0 fail, 8 skip** |
| Windows clap-validator (Wine) | **44 run, 35 pass, 0 fail, 9 skip** |
| Native DSP gate (`checks/dsp_gate.c`) | **7 pass / 0 xfail / 0 fail** (86 host params) |
| Legacy playback gate (`checks/playback.c`, 13 old patches) | **EXIT 0 PASS** |
| Native visual matrix (10 scenes × 4 visualizers) | **40/40 PASS** |
| Native input lifecycle | **15/15 PASS** |
| Hover/contrast | **2/2 PASS** |
| Flicker | **2/2 PASS** |
| Style switch | **4/4 distinct** |
| CLAP audio-symbol isolation | Linux **0**, Windows **0** audio backend symbols (font `cpal` color-table is NOT audio CPAL); standalone has CPAL (3687) |

## Per-prompt status
| # | Subsystem | Status |
|---|---|---|
| 01 | Baseline/recovery safeguards, 30-ID probe, factory asset | PASS |
| 02 | Pure engine, sample-accurate timing, block invariance | PASS |
| 03 | Lock-free notes/telemetry/observer, origin cancellation | PASS |
| 04 | Host wrappers exclusive ownership | **PARTIAL/BLOCKED** — vendor `plugin.lock`/zero-capacity state handshake/CLAP TryLock need ownership refactor; bulk GUI gestures gated |
| 05 | Typed parameter registry | PASS |
| 06 | Oscillator A/B banks/pitch/gain | PASS |
| 07 | Bandlimited warp + stereo unison | PASS |
| 08 | ADSR + note lifecycle | PASS |
| 09 | Stereo filter/drive/resonance/mix | PASS (drive latency-step at 0 documented) |
| 10 | LFO sync/custom curve | PASS |
| 11 | Chorus + delay | PASS |
| 12 | Stereo reverb + full FX chain + tail ProcessStatus | PASS |
| 13 | Macros + 8-row modulation matrix | PASS |
| 14 | MIDI bend/CC/sustain/panic, wheel origins | PASS (UI wheel widgets/device ports → P17) |
| 15 | Sample-clock arpeggiator | PASS |
| 16 | Patch model/factory/migration/browser/save-load | PASS (live apply/bank-switch/GUI browser → P17) |
| 17 | Settings telemetry + control integration | **PARTIAL** — telemetry footer/CPU/settings correctness/FX live knobs done; MOD/ARP/browser gestures, full device lifecycle, exhaustive sweep remain |
| 18 | Multi-instance asset sharing | PASS (lazy worker + native PSS/USS profiling remain) |
| 19 | Protected transport/ABI/worker/supervisor | PASS (native Windows crash injection unverified) |
| 20 | Mode/latency/offline | PASS core (live Settings toggle + standalone helper lifecycle + realtime helper path remain) |
| 21 | Integrated QA + release candidates | this report |

## Measurements
- **Latency**: Fast intrinsic D = 1 sample (drive bypass delay). Protected pipeline
  L = Q·ceil((2M+Q)/Q); M=512 → L=1088 frames ≈ 22.67 ms @48k, reported separately from D.
  Reported only at `activate()` (CLAP contract). Offline uses in-process core + exact L compensation.
- **CPU**: measured callback elapsed/budget smoothed → footer CPU% (not system CPU).
- **Memory**: shared immutable warp grid 3.72 MiB + bank 56 KiB ONCE/process; 16-instance warp
  USS ~59.5 MiB → ~3.72 MiB shared (≈55.8 MiB private reduction). Per-instance FX private
  (delay ~768 KiB, reverb ~52 KiB). Executable shared by loader.
- **Host params**: 86 (original 30 preserved in order + 56 appended: LFO sync/div, chorus/delay/
  reverb ×4, macros ×4, mod rows ×32, pitch_range, arp ×5). IDs/ranges in `src/engine/params.rs`
  + `src/lib.rs`; coverage in `docs/control-coverage.tsv`.

## Release candidates (separate folder; `dist`/existing releases untouched)
`work/release-candidate/` with `SHA256SUMS` + `SOURCE_REVISION`:
```
17ce029a521f4de3190ff1c1b55b80a470d88fbed09c8fd8a78aa75ed4c36f55  linux/clap/libtide.so
14b748925417f410125aa0f7b98b94404d7be0a10e662b7dd8d246b47b0823df  linux/standalone/tide
bbcf4df68afa7740a640867513de8d0fe23caa1ccd0aeb38b2c20209778edf24  windows/clap/tide.dll
8df531c8e452fe8ac14f47f445975f10fcc4f9f9ef3610cc3611e61f01d4c4bc  windows/standalone/tide.exe
3fb75374f71291b7415188c9e6a6691168effbc5f3875d956d11253f2774f138  worker/tide-engine-worker-linux
456a3e4daa9ca8f5f416d6d58155cd5cd23ca7d5360dd4aa9edbc5309e8d626d  worker/tide-engine-worker-windows.exe
```
Factory data `tide-tuned-20261129.json` included. Ten native themes + fonts bundled in the editor.

## Known limitations / UNVERIFIED (honest)
- **P04 vendor ownership** BLOCKED: standalone `wrapper.rs` per-callback `plugin.lock`, zero-capacity
  state handshake, CLAP `TryLock` need exclusive-ownership refactor; gates bulk GUI gestures and
  live Protected quiescent lifecycle. Not fake-enabled.
- **P17 control sweep** PARTIAL: FX page knobs live; MOD/ARP page gestures, macro knobs, power
  toggles, browser GUI rows/search/save-dialog, header preset navigation, live patch apply/bank
  switch, full device-lifecycle native test, exhaustive 10-scene per-control coverage remain.
- **ASIO** build-blocked (`asio-sys 0.4.0` offsets / no MinGW SDK) → marked unavailable, not fake.
- **Protected live selection**: transport/ABI/worker/supervisor/offline verified; realtime helper
  processing path + Settings UI toggle + standalone AudioManager helper spawn at quiescent Apply
  remain (Protected currently uses verified in-process+L path). Native Windows hardware crash/
  hang/kill/offline-export profiling UNVERIFIED (Wine/cross-compile ≠ native driver/host).
- **Listening tests / real DAW hosts / hardware MIDI**: no hardware in CI → UNVERIFIED, reported absent.
- **Velvet Horizon** showcase preset NOT added (unauditioned).
- Drive constant-latency: ~0.4-sample fractional group-delay step crossing drive=0 (documented P09).

## Release readiness
**Verified subset is release-candidate quality for Fast mode** (all DSP gates, validators, native
GUI matrix, RT guard, playback, multi-instance isolation, Protected transport). **NOT production-
grade claimed**: P04 ownership refactor + P17 full control sweep + live Protected lifecycle are
release-critical follow-ons. No automatic publishing/install/commit of `dist`. Exact follow-on:
resolve P04 vendor exclusive ownership → enable bulk GUI gestures + live Protected quiescent Apply →
complete P17 control coverage sweep → native Windows hardware QA.
---

## UPDATE — P17 control sweep completed (revision ea9a655+)

Every rendered sound control is now functional in the real standalone executable, verified
end-to-end by `gui-review/native-control-gestures.py` (**7/7 PASS**: knob drag, bool toggle click,
discrete selector step, master knob, pitch wheel held, page navigation).

**Root cause fixed:** `HostBoundary` previously resolved only float params, so bool/int/enum
controls (powers, oct/semi/unison, filter mode, LFO shape, MOD source/dest, ARP) silently no-op'd.
Now resolves ANY of the 88 params via `param_map` ParamPtr + `GuiContext::raw_*` API. Bool detection
corrected (`BoolParam::step_count == Some(1)`). The standalone setter path is a lock-free queue
(no audio-callback `plugin.lock`), so GUI gestures are RT-safe without the P04 vendor refactor.

**Wired live:** SYNTH (osc A/B power/bank/oct/semi/fine/position/warp/unison/level, filter
power/mode/cutoff/res/drive/mix, env power/ADSR/scale, LFO power/shape/sync/rate/phase/smooth,
FX strips/rows/stack, macros), MOD (8 indexed rows en/src/dst/depth), ARP (enable/dir/rate/oct/gate),
FX page, wheels (pitch spring/mod latch via lock-free PerfInput lane), header (master knob, preset
prev/next/favorite, name/dirty), browser (real factory list, search, categories, filtered rows,
SAVE, live count), preset load applies all scalars + routes + ARP + bank.

**Bank switching:** seed (`tide-original`) + recovered tuned (`tide-tuned-20261129`) banks shared
process-wide; preset load selects bank by `bank_id`; osc bank selector cycles. Tuned presets now
sound different (verified: tuned bank differs from seed, sine/bright endpoints preserved).

**UI prefs:** wave 2D/3D view + env graph scale cycle. Obsolete "SOUND CONTROLS INACTIVE" notice
removed (replaced with "FAST ENGINE"). Real footer telemetry (VOICES n/8, TEMPO, CPU%, L/R dB, CLIP).

**Param text roundtrip hardened:** magnitude-adaptive ~5-significant-figure format absorbs f32
normalized↔plain noise across all ranges (clap-validator param-conversions stable 36/0/8 ×3 runs).

**Final regression (this revision):** 200/200 CLAP, 214/214 standalone, 3/3 Protected IPC,
Linux validator 36/0/8, Wine validator 35/0/9, gate 7/0/0 (88 params), playback EXIT 0,
native visual 40/40, input lifecycle 29 PASS, control gestures 7/7, style 4/4.

**Release candidates rebuilt** (`work/release-candidate/`, SHA256SUMS + SOURCE_REVISION updated):
Linux/Windows CLAP + standalone + Protected worker. CLAP audio isolation re-verified (0 backend symbols).

**Still remaining (honest):** live Protected realtime helper processing path + Settings mode toggle
(Protected currently uses verified in-process+L offline-safe path); P04 vendor state-handoff ownership
refactor (affects bulk state Apply, NOT parameter gestures); native Windows hardware/DAW/listening QA;
ASIO build-blocked. Read-only graphs (filter/env/LFO/scope) render real prepared data.

---

## UPDATE — Windows installer (NSIS EXE)

`packaging/` adds a per-machine Windows installer built on the Linux host via NSIS 3.10
(`makensis.exe` under Wine). `bash packaging/build-windows-installer.sh` produces
`work/release-candidate/windows/installer/Tide-0.1.0-win64-setup.exe` (~20.9 MB, lzma2/solid).

Installs: `Tide.exe` + `tide-engine-worker.exe` + licenses → `C:\Program Files\Tide\`;
`Tide.clap` → `C:\Program Files\Common Files\CLAP\` (the requested default). Start-menu
group + desktop shortcut + Add/Remove-Programs uninstaller (removes app, CLAP, shortcuts,
registry; preserves the shared CLAP folder).

**Verified under Wine** (`packaging/test-windows-installer.sh`): **12/12 PASS** — silent
install asserts all paths/licenses/shortcut/ARP; silent uninstall asserts app dir, Tide.clap
and ARP key removed. Installed `Tide.clap` passes clap-validator 35/0/9.

**Tooling note:** Inno Setup was the first choice (`packaging/Tide.iss` kept as a real-Windows
alternative; ISCC compiles under Wine via Inno 6.2.2 + innoextract). Inno's installer hits an
unimplemented Wine API at runtime (error 120) so it can't be verified here; NSIS runs reliably
under Wine and is the primary verified build. Both yield equivalent EXE installers.

**Limits:** unsigned (SmartScreen warning); Win10+ x64 + admin; Wine test ≠ native Windows
hardware proof (real-hardware install UNVERIFIED); worker bundled but live Protected not wired.

---

## UPDATE — UI professionalization (knob feel, fit, settings, meters)

- **Knob/wheel gestures:** fixed the release bug (drag kept tracking after mouse-up until the
  next click) — root cause was `position_in(rect)?` swallowing `ButtonReleased` outside the knob.
  Now absolute-cursor tracking + unconditional release + `Grabbing` capture. Precision raised to
  **500px full-scale**, **Shift = ~2000px fine**. Native regression: release outside then hover →
  0 drift. Same fix for pitch/mod wheels.
- **Fit without scrolling:** compact density for SYNTH/FX/MOD/ARP (knob 30, macro 42, tighter
  padding/gaps, smaller scopes, FINE moved to knob row, macros percent readout, compact MOD rows).
  Verified native screenshots at 1280×800: all four pages fit, **no scrollbar**; scrollable kept as
  fallback for very small windows. PLAY keeps full density.
- **Audio settings:** backend/device/channels/rate/buffer pill rows → themed **pick_list dropdowns**
  (fixed width; long device names truncate; fixes text overflowing button bounds).
- **L/R meters:** now live from engine telemetry (−60…0 dB → 8 segments, hot top); "NO SIGNAL" only
  when silent. Verified 0 lit idle → 364 lit holding a note.
- Harness coordinates recalibrated for the compact layout; added knob-release regression check.
- **Regression:** 214/214 standalone; visual 40/40; controls 8/8; input/lifecycle 15/15; style 4/4;
  flicker 2/2; hover 2/2; Linux validator 36/0/8; Wine 35/0/9; gate 7/0/0; playback PASS;
  installer 12/12. Release candidates + installer rebuilt with the new UI (checksums refreshed).

### Installer refresh (verified current)
Rebuilt `Tide-0.1.0-win64-setup.exe` from the current UI source (SHA-256
`1dab2f32d5390390a74a37238935f76d68a709a5be6337a5f239746c6a8482c9`). Proven current by installing
under Wine and checksumming the result: installed `Tide.exe` and `Common Files\CLAP\Tide.clap`
match the fresh release build byte-for-byte. If an older setup.exe was run previously, re-run this
one (same path) to update an existing install; NSIS overwrites in place and preserves the CLAP folder.

---

## UPDATE — Pigments-style preset dropdown + detailed keyboard + divider

- **Preset dropdown:** header preset name is now a button (▾/▴ caret) opening a Pigments-style
  **overlay** panel (iced `stack` + `opaque`) below the header: clean search field at top + ✕,
  category pills, scrollable full-width preset list, count + SAVE. Selecting a preset loads it and
  closes; search/category filter live. Persistent browser strip/sidebars **removed** (clean main area).
- **Keyboard detail:** white-key separator lines, note-name labels (C D E F G A B) with octave on C
  (C3/C4) via canvas `fill_text`, black-key top gloss + bottom edge; pressed-highlight unchanged.
- **Divider:** 1px theme-border horizontal rule between the page and the keyboard row.
- **Verified:** new `gui-review/native-preset-menu.py` 4/4 (open / search present / category filter /
  select loads+closes); controls 8/8; input/lifecycle 15/15; visual 40/40; style 4/4; flicker 2/2;
  hover 2/2; 214/214 unit; Linux validator 36/0/8; gate 7/0/0; playback PASS; installer 12/12.
- Harness coordinates recalibrated for the removed browser strip / settings layout.
- Release candidates + installer rebuilt (installer SHA-256 567d1c84…).

---

## UPDATE — Functional fixes: ADSR, macros, FX, wavetables, ARP piano roll

1. **ADSR fixed (root cause):** envelope `v.level` was computed but never multiplied into the
   oscillator gains. Now `g = amp*gain*level*velocity/n`. Attack fades in, decay falls to sustain,
   release fades to silence (render-tests 3/3).
2. **Macros functional:** Motion now audible with LFO off (internal fallback modulator); Tone/Space/
   Texture verified by render-tests (brighten / wave-change / release-lengthen) 4/4.
3. **FX verified:** chorus/delay/reverb render-tests (echo after source stops, reverb tail, chorus
   modulation, off-transparent) 4/4. Chain functional when enabled.
4. **Wavetables:** multi-bank oscillator — procedural sine/saw/square/tri/pulse25/supersaw + 9 imported
   Pigments wavetables (compacted ≤8×2048 frames at build time from `~/.wine/.../Arturia/Samples/Pigments`);
   Serum-compatible `.wav`/`.raw` importer; per-osc `a_bank`/`b_bank` + UI bank selector (index 0 = original
   seed bank). Serum 2's own factory wavetables are embedded in `Serum2.vst3` (not loose files), so the
   installed Pigments library + procedural shapes + importer were used (user-approved). Render-test sine-vs-saw.
5. **ARP piano roll + routing:** 16-step × 8-row click-to-place grid (pattern mode), `arp_route` Both/A/B
   gating per-osc; pattern persisted in patch; lock-free GUI→audio pattern. Render-tests 2/2.

**Verification:** 232/232 standalone; controls 8/8; preset-menu 4/4; input 15/15; visual 40/40;
Linux validator 36/0/8; gate 7/0/0; playback PASS; installer 12/12. RC + installer rebuilt
(installer SHA-256 bfa7fc4d…). Commits c774a0c, 01e949a, f16a5e7, 8b627a1 + this.

---

## UPDATE — 4 Serum oscillators + joystick + real scopes + optimal scaling (WS1-7)

- **4 oscillators A/B/C/D** with Serum-manual feature set: WT POS smooth morph; unison 1-16
  (Linear/Super/Exp/Inv/Random; STACK Off/12/12+7/C-12/C-24; WIDTH/DETUNE/BLEND); warp modes
  Off/Bend±/PWM/Sync/Asym/Mirror/Fold/Distort/FM/AM/RM; phase/pan/level; auto CPU subvoice budget.
- **Joystick XY** bilinear 4-corner osc mix (center unity), X/Y assignable to LFO1/macros/wheel;
  persisted in patch. Render-tests: C/D sound, warp distinct, joystick solo/center, LFO-mod mix.
- **Real scopes**: tall 2D current-frame + 3D receding wavetable surface (current frame highlighted),
  replacing static ribbons — the sine is now clearly visible.
- **Optimal scaling**: Palette.scale + responsive auto-fit (per-page design height) × user zoom
  (50-200%, UI SCALE pills); min window 640×400. At 1280×800 the full 4-osc synth + joystick fits
  with NO scrollbar; 75%/50% scale uniformly (50% synth may scroll slightly at min scale).
- **Verification**: 237/237 unit; controls 8/8; input 15/15; preset-menu 4/4; visual 40/40;
  style 4/4; flicker 2/2; hover 2/2; Linux validator 36/0/8; gate 7/0/0; playback PASS; installer 12/12.
- **All artifacts rebuilt** (Linux+Windows CLAP/standalone/worker + both installers); SHA256SUMS +
  SOURCE_REVISION refreshed. Installer SHA-256 7f3d43d8…. Commits 7fa5f0c, c524b4b, d9a40b7, fa07e80 + this.

---

## UPDATE — Borderless standalone window + custom theme title bar

- **OS decorations removed** for the standalone app on X11 and Win32. Vendored `baseview` 0.4.2 and
  `iced_baseview` 0.6.0 under `vendor/` with `[patch.crates-io]`; added `WindowSettings.decorations`
  (X11 `_MOTIF_WM_HINTS`, Win32 strips `WS_CAPTION|WS_SIZEBOX|WS_MINIMIZEBOX|WS_MAXIMIZEBOX`).
- **Window controls wired** through the previously-unsupported iced baseview actions: drag
  (`_NET_WM_MOVERESIZE` / `WM_SYSCOMMAND SC_MOVE`), edge-resize (8 directions), minimize
  (`WM_CHANGE_STATE` / `SC_MINIMIZE`), maximize-toggle (`_NET_WM_STATE` / `SC_MAXIMIZE/SC_RESTORE`),
  close. macOS left best-effort (no-op) — not a deliverable target.
- **Custom title bar**: theme-colored, perfectly square strip above the header with a drag region
  (TIDE) and modern canvas-text — / □ / ✕ buttons; thin edge + corner resize grips overlay the
  borderless window. Scales with the auto-fit/zoom palette; CLAP embedded editor unchanged.
- **Verification**: close button terminates (XTEST click, exit 0); min/max/drag/edge/corner clicks
  safe under Xvfb. 237/237 unit; controls 8/8; input 15/15; preset-menu 4/4; visual 40/40; style 4/4;
  flicker 2/2; hover 2/2; Linux validator 36/0/8; Wine validator 35/0/9; gate 7/0/0; playback EXIT=0;
  installer 12/12. Pixel harnesses recalibrated for the title-bar offset (synth +13, settings +26).
- **All artifacts rebuilt** + SHA256SUMS/SOURCE_REVISION refreshed. Installer SHA-256 5f0b54ef….

---

## UPDATE — Serum 2 parity program P0: foundations (design, inventory, vendored data, corpus baseline)

- **Program approved + committed**: design spec (`docs/superpowers/specs/2026-12-08-serum2-parity-design.md`)
  + master plan (`docs/superpowers/plans/2026-12-08-serum2-parity.md`): 15 phases P0–P14, patch-driven
  core (approach A), full editing UI, granular/spectral included, re-baseline-to-Serum, performance-subset
  host automation, no automated A/B gate (tests + advisory listening).
- **Parity inventory** (`docs/serum2-parity-inventory.md`, 2196 lines): manual-extracted tables — 62 warp
  modes, full filter families (+Var), 16 FX types/modes, env/LFO/matrix semantics, voicing/arp, 4 sample
  engines; preset-string↔manual mappings; consolidated probe plan P-1…P-8 with phase owners.
- **Vendored data** (`src/serum/defaults.json` + `vendor/NOTICE.md`): MIT `wiillownet/serum2-preset-loader`
  measurements ported (9 modules with real defaults + knob laws + FX type-id table). `btesser/serum2vital`
  found **GPL-3.0 → excluded**; its 4 laws + FX defaults go to independent re-measurement (probe P-1/P-2).
  `source_ids` marked unverified (probe P-4). No Xfer content redistributed.
- **Corpus scanner** (`tools/serum/corpus_scan.py`, stdlib + zstd CLI): 626/626 decoded, 0 failures;
  content resolution 100% — WT 191/191 (slash-normalized), samples 100/100, SFZ 3192/3192 (end-of-line
  `sample=` parsing, any-depth base dirs), IR 75/75 (**case-insensitive fallback**: `maze.flac`→`Maze.flac`).
  Baseline coverage (`docs/serum2-coverage-baseline.md`): slot median 20, 625/626 use 4 envs, 208 mono,
  17 dist modes, chaos LFO types Rossler/Lorenz/RandomSH/Path, two warp slots per osc (menu strings).
  Listening protocol (`docs/serum2-listening-protocol.md`): 12 reference presets + standard MIDI + M1–M12.
- **Verification**: baseline re-verified at phase start — 237/237 unit, gate 7/0/0. P0 changes no engine
  code; scanner `--check` green (626/0/0-missing). Full GUI/validator/installer suite re-runs at P1.
- **Final-review fix pass** (9 Important findings, 0 Critical): scanner hardened (hostile
  decodable presets → recorded failures; SFZ opcode-boundary/comment parsing; `--check`
  pins SFZ/IR resolution + unique counts; 14 regression tests RED→GREEN); inventory
  cross-check now data-driven (`--cross-check`, 193/193 observed strings incl. complete
  filter/warp/reverb/dist/sub/noise appendix with UNRESOLVED+probe owners); reverb
  kAbyss/kSpace, source-ids 39–44/47/48, osc-token alias (kOsc_WT≡kOsc_Wavetable),
  defaults schema/accessor contract reconciled across spec/plan/inventory/NOTICE;
  listening set diversified (Chord/Drum/Brass/Bell/Acid). SFZ unique pin 3192→2709
  (slash-normalization merges duplicates; all resolve).
- Commits 3d3cf61, 1533ed7, eaa8407, 46b780d, a15be09 + fix pass. Next: P1 parser (`src/serum/`, ciborium + ruzstd).

---

## UPDATE — Serum 2 parity program P1: native `.SerumPreset` parser

- **`src/serum/`** (read-only parser, pure-Rust deps `ciborium 0.2.2` + `ruzstd 0.9.1`):
  XferJson container → zstd decode (declared-size verified, 16 MiB JSON / 64 MiB CBOR caps)
  → CBOR module IR (`PVal` incl. Null, `Module.plain/extra`, `SerumPreset.top` for non-map
  top-level entries). `SerumError` {Magic, Json, Size, Encoding, Zstd, Cbor, TooLarge}.
- **Defaults accessors**: `Module::f32` expands absent keys from vendored MIT
  `defaults.json` (rich-object `default_stored`, Env per-instance Env1..4); unknown → caller default.
- **Paths/SFZ**: `normalize_rel_path` (slash/backslash/dup-collapse, `../` kept) +
  `sfz_sample_refs` (opcode-boundary, next-opcode termination, `//` comments) — mirrors scanner.
- **Corpus smoke**: `parse_entire_local_corpus` (ignored; `tools/serum/parse_all.sh`) →
  **626/626 factory presets parse**, versions ⊆ 2.0.11–2.0.15. Root-caught + fixed CBOR-null
  rejection (MidiClip expressionEvents) via `PVal::Null` (TDD).
- **Verification**: 258/258 unit (+1 ignored corpus); gate 7/0/0; playback EXIT=0; Linux
  validator 36/0/8; Wine validator 35/0/9; GUI 40/40, 8/8, input exit=0/0 FAIL, 4/4, 4/4,
  2/2, 2/2; native release + windows-gnu cross rebuilt. Parser not yet engine-wired (P2).
- **Final-review fix pass**: Critical IR-amplification bomb (2 KB preset → 4 GB RSS) fixed
  with a linear CBOR pre-scan budget (≤1M items, ≤64 depth, definite-length only) before
  deserialization; 9 hostile-input cases pinned as tests (bomb, nesting, i64 overflow,
  declared-zero, empty payload, non-text keys, wrong-type plainParams, duplicate-key
  last-wins, trailing-byte leniency). Fixture builder gained 64-bit CBOR heads.
- Commits 889d743, 5995b98, 08a257e, 3f3996d, 4bc8b41, fa6e580 + fix pass. Next: P2a patch-driven core.

---

## UPDATE — Serum 2 parity program P2a: patch-driven core

- **Patch v2** (`src/patch.rs`): `PatchV2` (schema 2) = legacy param-core (1:1 with the
  146 host params) + `ContentRefs` (wavetable/sample/IR/SFZ path refs) + extensible
  `ModuleTree` (empty scaffolding; phases P3+ populate). Lossless `from_v1`/`to_v1`,
  validation reuses the v1 core, bounded JSON. `PatchDoc` = persisted non-param state.
- **RenderPatch + PatchSlot** (`src/engine/render_patch.rs`): immutable engine snapshot
  (tempo_fallback, lfo_curve, bank_id, content) swapped off-RT. **PatchSlot** (AtomicPtr +
  retain-all-stored Arcs) replaces arc_swap: readers clone an Arc that is never the last
  ref → zero RT deallocation under churn (arc_swap's debt readers reclaimed on the RT
  thread — measured 18 heap ops, fixed). Engine consumes `tempo_fallback` when the host
  provides no transport tempo (default 120 → sound identical).
- **State persistence**: `Controls` gains `#[persist="tide_patch"] patch_state: PatchState`
  (custom `PersistentField`); `set` rebuilds + swaps RenderPatch off-RT; serialize/deserialize
  _fields round-trip the doc. Engine shares the slot with Controls (GUI/state writer).
  Editor preset load rebuilds the snapshot; `capture_patch_v2` merges params + doc.
- **Sound EXACTLY unchanged**: legacy param→SampleControls→DSP path untouched; dsp_gate
  7/0/0, playback EXIT=0, all GUI harnesses green.
- **Verification**: 281/281 unit (+1 ignored corpus 626/626); RT churn test (concurrent
  swaps, 0 heap ops), held-note-survives-swap, v1-state-load, state-field roundtrip,
  capture-v2 merge; gate 7/0/0; playback EXIT=0; Linux validator 36/0/8; Wine 35/0/9;
  GUI 40/40, 8/8, input 0-FAIL, 4/4, 4/4, 2/2, 2/2; protected_ipc 3/3; native
  lib/standalone/worker + windows-gnu cross rebuilt.
- **Rulings**: v2 incremental module migration (one owner per field); appended performance
  params staged to wiring phases (none inert in P2a); PatchSlot replaces arc_swap for
  hard-RT safety. Next: P2b content registry.
- **Final-review fix pass** (0 Critical, 5 Important): tempo telemetry now publishes the
  audible fallback (was 0 sentinel); `PatchDoc::sanitize` guards persisted state (tempo
  clamp, invalid-curve drop); GUI Save merges the persisted doc (no silent curve/bank/tempo
  loss); `set_doc` holds the doc lock across render-swap + write (no doc↔render desync);
  PatchSlot store is retain-then-publish (panic-safe). Tracked for P2b: off-RT grace-period
  reclamation of PatchSlot retention (unbounded under automated cycling). 284/284 unit;
  all gates re-verified green.

---

## UPDATE — Serum 2 parity program P2b: content registry

- **`src/engine/content.rs`**: runtime name-keyed `ContentRegistry` (root + lazily-built
  per-area `PathIndex` + bounded FIFO caches, all off-RT). Resolution: normalize →
  exact/suffix match across areas (priority order) → `../`-stripped tail for cross-area
  refs; case-insensitive; only indexed files within root resolve (no `../` escape).
- **Loaders**: WAV wavetable (RIFF + `clm ` frame chunk, PCM16/24/float32, full frame
  depth, resample to 2048, bounded); WAV audio (interleaved); FLAC via `claxon 0.4.3`
  (i32→f32 by bit depth, bounded); SFZ region parser (key/vel zones, `sample=` to EOL).
- **API**: `resolve_wt/sample/ir/sfz/sfz_sample` → `Arc<WtTable/SampleData/SfzInstrument>`
  or `ContentError::{Missing,Io,Format}` (Missing → upstream badge/fallback).
- **PatchSlot retention reclamation** (P2a carry): epoch-grace — `tick()` per
  process_sample; `store()` reclaims retired snapshots past 2 epochs with sole reference.
  Retention now bounded (≤3 under cycling); churn test still 0 RT heap ops.
- **SFZ `//` comment-boundary fix**: duplicate slashes inside sample paths were truncated
  as comments (→ directory refs); fixed in `serum/paths.rs` + `corpus_scan.py` to strip
  `//` only at a token boundary. Corrected corpus sfz refs 2709→3192 (all resolve).
- **Verification**: 307/307 unit + 2 ignored; real-corpus env-gated test resolves
  **wt=191 samp=100 sfz=3192 ir=75, 0 missing** (matches scanner) + loads one of each kind;
  gate 7/0/0; playback EXIT=0; validators 36/0/8 + 35/0/9; GUI 40/40, 8/8, input 0-FAIL,
  4/4, 4/4, 2/2, 2/2; protected_ipc 3/3; native lib/standalone/worker + windows-gnu rebuilt.
  Sound unchanged (registry not yet DSP-consumed; P3 wires wavetables). Next: P3.
- **Final-review fix pass** (1 Critical, 7 Important): committed the claxon dep (HEAD
  builds clean); `parse_sfz` reuses the token-boundary comment stripper; OOM bounds
  moved PRE-decode (frame/sample counts from data size, FLAC streaminfo pre-check,
  256 MiB file-read cap); caches byte-budgeted (256/512/16 MiB) + entry caps; PatchSlot
  safety docs + `load()` thread contract corrected, epoch AcqRel, held-clone guard test;
  WT resolution restricted to Tables; index skips symlinks; pcm24 sign-extension pinned.
  Tracked for P11: base-dir-aware SFZ sample resolution + scanner path-identity check.
  310/310 unit; corpus 0-missing; all gates re-verified green.

---

## UPDATE — Serum 2 parity program P3: wavetable parity

- **Bandlimited mipmaps** (`src/engine/mipmap.rs`): per-band harmonic-limited frame
  sets (caps 256…1, rustfft, off-RT). Runtime picks the safest cap per subvoice pitch
  and morphs within it — **retires the `inc*5` sine-fallback guard** (no aliasing, no
  collapse to frame 0). High-pitch saw retains its 2nd harmonic (test).
- **Runtime bank registry** (`BankRegistry`): RT-safe appendable name-keyed banks
  (AtomicPtr + retain-all, same pattern as PatchSlot); legacy u8 indices are a stable
  prefix; Serum tables append after them (P4 wires). `Engine::append_banks`/`bank_index`.
- **Unison parity**: random start phase per subvoice (deterministic hash, no RT alloc);
  A/B host unison cap 8→16 (sanitize 16). Param inventory re-baselined (a/b_rphase).
- **Second warp slot**: `OscExtra.warp2_mode/warp2` applied after warp 1 (Off=identity);
  8 host params (a..d_wmode2/warp2). Param inventory re-baselined.
- **`checks/cpu_gate.c`**: realtime worst-case gate (8 voices × 16 unison × 4 osc @
  44.1k/256) → **5.1% load, avg 0.296 ms vs 5.805 ms budget**, finite output, sustainable.
- **Sound change is intentional** (bandlimiting); dsp_gate fixtures unchanged at gate
  test pitches (gate 7/0/0). Neutral Init recognizable.
- **Verification**: 320/320 unit + 2 ignored; gate 7/0/0; cpu_gate PASS; playback EXIT=0;
  validators 36/0/8 + 35/0/9; GUI 40/40, 8/8, input 0-FAIL, 4/4, 4/4, 2/2, 2/2;
  protected_ipc 3/3; native lib/standalone + windows-gnu rebuilt. Next: P4 converter/browser.
- **P3 final-review fix pass** (0 Critical, 5 Important): warp2 refactored to phase/sample
  composition (Fold+Bend now keeps Fold; ordering test); cpu_gate loads its real worst case
  (1-note 16-unison case + peak assertion + REQUIRE param matches); unison budget-scaling
  test; high-pitch HF-bandlimiting assertion. Dead warp.rs grids deferred to P4 (ruling).
  322/322 unit; all gates re-verified green.

---

## UPDATE — Serum 2 parity program P4: converter + browser

- **Converter** (`src/patch/convert.rs`): Serum IR → Patch v2 best-effort (osc A/B/C,
  pitch, WT pos+path, warp menu→mode, unison, filter 1, amp env, LFO 1, macros 0-3,
  first 8 mod routes, FX chorus/delay/reverb, arp) + per-preset `coverage` notes for
  every dropped feature (sub/noise, filter 2, envs 2-4, LFOs 2-10, macros 5-8, slots>8,
  FX racks, voicing, sample/granular/spectral/multisample engines).
- **626 factory bank** embedded (`assets/factory/serum2/bank.json`, 2 MB parameter data;
  PROVENANCE.md: personal use, no Xfer audio embedded, runtime path resolution).
  `generate_serum_bank` dev tool converts the whole corpus (0 parse fails).
- **Runtime WT loading**: `Bank.name` → `Arc<str>`, `Bank::from_wt`, process-wide
  `shared_banks()`/`shared_content()`, `Engine::with_shared_banks`; preset load resolves
  Serum WT paths → appends runtime banks → sets osc indices; missing → seed fallback.
- **Browser**: holds Patch v2, Serum folder categories (dynamic pills), tags, search,
  coverage badges ('*' = partial); Serum Init sole init; legacy 13 retained for migration.
- **Coverage report** (`docs/serum2-coverage-report.md`): 626 converted, 543 reference
  wavetables; P5 modulation is the largest deferred group.
- **Verification**: 327/327 unit + 3 ignored; gate 7/0/0; cpu_gate PASS; playback EXIT=0;
  validators 36/0/8 + 35/0/9; GUI 40/40, 8/8, preset-menu 4/4, 4/4, 2/2, 2/2, input 0-FAIL;
  protected_ipc 3/3; installer 12/12; RC binaries + SHA256SUMS + SOURCE_REVISION refreshed.
  Original 30 host param IDs preserved. Next: P5 modulation.
- **P4 final-review fix pass** (3 Critical, 10 Important): bank host params 0..16→0..255
  (runtime Serum banks reachable); WT-pos corrected to the 1..256 stored law (435 mid-scale
  presets, was 0); mod routes read from `extra` + destModuleID (1417 mapped routes, was 0);
  filter drive 0..100→dB; detune sqrt law; coverage gated on usage + clamp notes; Save As
  captures structural params; NaN sanitize; append lock+dedupe; category pills wrap;
  preset-menu harness recalibrated (4/4). Volume kept dB (808 reference: vol 0 = unity).
  Bank regenerated. 329/329 unit + corpus invariants; gate 7/0/0; cpu_gate PASS;
  validators 36/0/8 + 35/0/9; GUI all green; protected 3/3; installer 12/12.

## P5 — Modulation core (64-slot matrix, 8 assignable macros, 4 envs, 10 LFOs)
- Expanded ModSource to 27 typed variants (Env1-4, Lfo1-10, Macro1-8, Note, Velocity,
  Aftertouch, Random); 64-slot matrix (rows 0-7 host-param-backed, rows 8-63 in the
  RT-safe RenderPatch module tree). 8 assignable macro host params (macro5-8 appended;
  original 146 IDs preserved). LFO2-10 + ENV1-4 + performance sources evaluated per sample.
- Converter maps verified Serum source ids (LFO n=5+n, Macro n=24+n; probe_source_ids
  100% corpus co-occurrence): mapped routes 1417 -> 2282. LFO2-10 rate/sync + macro5-8
  values mapped; shape/tension/mode + synced-rate law tracked P5b with coverage notes.
- Final review: 0 Critical, 4 Important — all fixed (live aftertouch from MIDI pressure;
  idle-zero mod envelopes (no startup blip); complete reset of P5 transient state;
  module-tree NaN sanitize in PatchDoc/PatchV2). 338/338 unit + 5 ignored.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux validator 36/0/8; Wine validator 35/0/9
  (no-standalone CLAP DLL); playback EXIT=0; GUI all green (visual 40/40, gestures 8/8,
  preset-menu 4/4, style 4/4, hover 2/2, flicker 2/2); protected 3/3; installer 12/12.
- NOTE: Windows CLAP DLL must be built `--lib` (no standalone) for validation/distribution;
  the standalone-feature DLL's audio backend asserts under Wine's suspended HDMI sink.

## P6 — Filters/routing (Serum type families)
- FilterMode expanded 5 -> 23 (stable ids; LegacyLP6 default preserved): MG ladder
  6/12/18/24 (stable 4-pole, tanh-limited feedback), LadderMg/Acid/EMS/DirtyMg,
  SVF L/H/B 12/18/24 (biquad cascade; 18 = biquad + one-pole), Multi HP12/LH12.
- Converter maps Serum kParamType strings to families; coverage notes for every
  non-exact type (BandReject/ExpBPF/LNH/BPN/H6/exotics) + Multi semantics probe.
- Final review: 1 Critical (H18 used a lowpass one-pole -> fixed to highpass),
  2 Important (converter coverage regression -> restored; stale mode on switch to
  LegacyLP6 -> unconditional mode sync). 348/348 unit + 5 ignored.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux validator 36/0/8; Wine 35/0/9;
  playback EXIT=0; GUI all green; protected 3/3; installer 12/12.
- P6b tracked: 2nd voice filter + per-osc routing + 2 FX busses + fat/level/pan +
  full GUI routing page; exotic filter types (Diffuser/RM/Wsp/Comb/Phaser/Exp).

## P7 — FX I (rack framework + 5 effects)
- New src/fx.rs: FxRack (ordered units, ~20 ms enable ramps, dry/wet, decaying tails)
  + EQ (3-band peaking), Compressor (feed-forward envelope, threshold/ratio/makeup),
  Distortion (Tanh/Asym/Diode/SineShaper, identity at drive 0), Utils (gain/M-S width/
  constant-power pan), FXFilter (P6 families, independent L/R). Law-tested.
- Engine rack shared with PatchState; production set_doc rebuilds it off-RT; audio
  try_locks (no block/alloc). Converter maps FXEQ/Comp/Distortion/Utils into rack
  configs from plainParams; FXFilter coverage-only until P7b. 596 presets carry racks.
- Final review: 2 Critical (rack unreachable in production -> shared-rack set_doc
  rebuild; silencing FXFilter default -> coverage-only), 3 Important (FxFilter stereo
  -> dual filters; plainParams nesting; per-kind sanitize clamps). 363/363 unit.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI all green; protected 3/3; installer 12/12.
- P7b tracked: GUI rack editor; FXFilter params + full FX param surfaces; legacy
  chorus/delay/reverb migration (P8/P9); distortion drive-0 gain continuity.

## P8 — FX II (modulation FX + delay sync)
- Added Flanger (modulated delay + feedback), Phaser (allpass cascade, negative-g
  sweep for mid notches), HyperD (detuned stereo delays), Bode (quadrature ring-mod
  freq shifter, independent L/R), FxDelay (tempo sync ladder + ping-pong) as rack units.
- Converter maps FXFlanger/Phaser/HyperD/Bode/Delay into rack configs with mix knob;
  FXDelay migrated from legacy to rack. Rack delay tail reported to host.
- Final review: 1 Critical (Bode dual-mono -> independent L/R chains), 4 Important
  (Bode image suppression -> ring-mod coverage; phaser top-octave confinement ->
  negative-g sweep; converter mix=1.0 regression -> mix mapping; rack delay tail ->
  effect_tail_samples). 370/370 unit.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI all green; protected 3/3; installer 12/12.
- P8b tracked: true Hilbert-pair Bode (image suppression), spectral law tests,
  per-kind rack payload (memory), full FX param surfaces + GUI, dotted/triplet sync.

## P9 — FX III (Conv + SplitMS)
- Conv: single-partition overlap-add FFT convolution (rustfft), preallocated plans/
  buffers, RT alloc-free (verified by in-repo alloc-guard test across 8 block
  boundaries). Delta-IR identity + known-IR law tests. SplitMS M/S encode/decode.
- Converter maps FXSplitMS -> rack; FXConv/FXSplit/FXSplit3 coverage-only; FXReverb
  type RT60 law deferred (P9b probe).
- Final review: 0 Critical, 3 Important — FXConv placeholder latency regression ->
  coverage-only (I2); Conv 1024-tap cap documented (I1); Conv RT alloc-guard test (I3).
  374/374 unit. Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9;
  playback EXIT=0; GUI green; protected 3/3; installer 12/12.
- P9b tracked: uniform partitioned Conv (long IRs) + registry IR loading + host
  latency compensation; reverb type RT60 laws; LR Split/Split3 parallel routing;
  cpu_gate conv case; per-kind rack payload (memory).

## P10 — Sub/noise + voicing
- subnoise.rs: SubShape (sine/rounded-rect/triangle/square/saw), NoiseGen (white LCG/
  pink Kellet/brown integrator, bounded, per-voice seeded), tuning law (430-450).
- OscBase osc_type/shape; engine renders sub/noise in C/D; c_type/c_shape/d_type/
  d_shape host params wired through load + sample_controls + capture (production path).
- Converter maps Oscillator3->noise D (kParamNoiseType), Oscillator4->sub C (k-prefixed
  shapes), dB gain law, honors enable.
- Final review: 1 Critical (sub/noise inert in production -> host-param wiring),
  7 Important (noise key, sub k-prefix, gain law, brown bound, per-voice seed, tuning
  dead code, force-on) — all fixed or deferred P10b. 381/381 unit.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI green; protected 3/3; installer 12/12.
- P10b tracked: master tuning wiring + param; mono/legato/porta voicing; poly<=32;
  oversampling 2x/4x + CLAP latency comp; bandlimited sub; Geiger/kPulse; GUI voicing page.

## P11 — Sampler/multisample (core module)
- sampler.rs: SamplePlayer (one-shot/loop, fractional interpolation, start/end/gain,
  click-free wrap), SFZ select_region (key/vel zones), pitch_inc law. RT alloc-free.
- Law tests: one-shot stops, loop click-free, zone key/vel selection, pitch law,
  hostile-inc guard, empty-sample, fractional loop.
- Final review: 0 Critical/Important; 4 Minor (hostile-inc guard, empty finished,
  loop-boundary doc, test gaps) — fixed. 388/388 unit.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI green; protected 3/3; installer 12/12.
- P11b tracked: engine sample playback wiring (osc_type 3, load sample data into
  voices via content registry), sample-osc warp/unison/pan, amp_veltrack, GUI sampler
  panel, embedded_sfz resolution. Converter notes sample engines "P11b playback".

## P12 — Granular (core module)
- granular.rs: deterministic GrainEngine (fixed 32-grain pool, density scheduling,
  Hann window, scan advance, seeded per-grain pitch/pos jitter, overlap normalization).
  RT alloc-free. Law tests: Hann shape, determinism (same/different seed), scan
  advance/bounded, zero-density silence.
- Final review: 0 Critical, 3 Important (density finite cap, Hann endpoint off-by-one
  + len1, pool-cap normalization) + 3 Minor (f64 sched, scan_inc guard) — fixed.
  393/393 unit.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI green; protected 3/3; installer 12/12.
- P12b tracked: granular oscillator integration (osc_type 4), warp/unison, X-Y pad,
  scan loop, GUI granular panel.

## P13 — Spectral (core module)
- spectral.rs: SpectralProcessor (rustfft N=1024, bin filtering low/high/band,
  conjugate-mirror zeroing, bypass FFT->IFFT identity). RT alloc-free. Law tests:
  bypass identity, low/high cut, band-pass, filtered boundedness, edge cases.
- Final review: 0 Critical/Important; 3 Minor (defensive output, filtered-bounded
  test, edge-case tests) — fixed. 400/400 unit.
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI green; protected 3/3; installer 12/12.
- P13b tracked: spectral oscillator integration (overlap-add streaming, scan/cut/
  filter/mix/high-low freq params), warp/unison, GUI spectral panel.

## P14 — Finish (program complete)
- Arp parity: swing (off-beat shuffle, 0..0.5) + latch (hold after release) + host
  params + converter mapping (kParamSwing/kParamLatch/kParamGate) + law tests
  (swing alternation, zero-swing uniform, latch hold/release).
- Coverage report finalized: 626 presets, 2282 mapped mod routes, 618 FX-rack
  presets, 563 sub/noise presets; deferred features recorded per preset.
- Full harness recalibration pass: visual 40/40, gestures 8/8, preset-menu 4/4,
  style 4/4, hover 2/2, flicker 2/2.
- Final gates: dsp_gate 7/0/0; cpu_gate PASS; Linux validator 36/0/8; Wine 35/0/9;
  playback EXIT=0; protected 3/3; installer 12/12. 403/403 unit + 5 ignored.
- Release candidate refreshed: binaries + SHA256SUMS + SOURCE_REVISION.

## Program summary (P0–P14)
Serum-2 parity program delivered P0–P14. Core DSP modules (wavetable mipmaps,
64-slot modulation, filter families, FX rack, sub/noise, sampler, granular,
spectral, arp) are law-tested and RT-safe; the 626-preset factory bank converts
best-effort with per-preset coverage. Each phase passed an independent code review
with Critical/Important findings fixed. Remaining best-effort gaps (full engine
integration of the sampler/granular/spectral modules, GUI editors, voicing/
oversampling, exotic types) are tracked as P*b follow-ups in the ledger.

## Preset folder + installer choice (feature)
- New src/preset_store.rs: default folder ~/Documents/Tide/Presets (TIDE_PRESET_DIR
  override), idempotent factory seeding (626 JSON files), bounded folder scan,
  atomic Save As. Browser loads from the folder at boot (Init preserved); Save As
  writes to disk.
- Settings PRESETS panel: preset-folder text field + Browse (rfd pick_folder) +
  Apply; persisted in appearance.json (preset_folder); Windows config-dir branch
  (%APPDATA%). Changing the folder rescans the browser.
- Windows installer: NSIS preset-folder choice page (default Documents\Tide\Presets),
  installs the 626 factory preset files, records the choice in %APPDATA%\tide\
  preset_folder.txt (app honors it) + registry. Uninstall preserves user presets.
- Tests: preset_store seed/scan/save/idempotent/skip-invalid (6), with_presets,
  prefs serde-default; installer harness 14/14 (presets installed + override).
- Gates: dsp_gate 7/0/0; cpu_gate PASS; Linux 36/0/8; Wine 35/0/9; playback EXIT=0;
  GUI all green (preset menu loads folder presets); protected 3/3; installer 14/14.
- Both Linux + Windows binaries refreshed; installer rebuilt with latest Tide.
