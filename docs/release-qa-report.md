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