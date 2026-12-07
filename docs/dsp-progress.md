# Tide DSP — implementation progress

Authoritative pack: `/home/zephyradmin/Downloads/Tide_DSP_Qwen_Pack` (HEAD at audit
`d31bbd295c61acce25a0b34f6a5d9ab399a1a057`). User override: advance automatically after
each prompt's acceptance criteria; commit after each prompt; never push/publish.

## Prompt 01 — Baseline and recovery safeguards — DONE

- Revision: `d31bbd295c61acce25a0b34f6a5d9ab399a1a057` (clean tracked tree at start).
- Lockfile sha256 `563f97a07bd1eb9e935fd5865d1df5aa011e20e5469b109caa5a4cc4d9e7c96c`;
  vendor tree `8b5981443dadfbef5ac7c7dfdc0b41a6b78df4a7` (tracked, patch applies).
- Fresh reproducible builds (project-local toolchain, separate invocations), staged to
  `work/dsp-stage/01/` (NOT dist/ or installed): all four EXIT 0.
  - linux/clap/libtide.so `f767bb4487b2caf5a9e85c22a74e6aa7118ad9b7315355a5862ddc3c977afb71`
  - linux/standalone/tide `f443b2958fe47a24de40f8f3a15eb3e45cb2e3e17ffc6d1e082882c59371e7ee`
  - windows/clap/tide.dll `320e18ae4d81f5023a55f5c469821cd77beeaebb6844aaaea82c85cd9e9ac21b`
  - windows/standalone/tide.exe `a0daa2e1f5a40d12ac02f79f91304cb3d9b6b788c6f574ad486300be24b46295`
  (GUI-phase `gui-review/builds/` hashes preserved untouched; linux default-target vs
  `--target x86_64-unknown-linux-gnu` dirs differ only by build path.)
- Tests (exact commands in `work/dsp-stage/01/logs/`):
  - `cargo test --lib --locked` → 55/55; `--features standalone` → 64/64 (baseline preserved).
  - `rustc --edition=2024 --test checks/audio.rs` → 5/5 (legacy helpers only).
  - native validator linux 44 run/36 pass/0 fail/8 skip; Wine windows 44/35/0/9.
  - Windows `--lib` links 0 CPAL audio symbols (isolation intact).
  - `checks/param_probe.c` vs fresh linux CLAP: 30 PARAM rows, IDENTICAL to
    `gui-review/baseline-param-probe.txt`; 14 A/B params zero RMS spread (unwired).
  - `checks/playback.c` (via repro-playback) line 278 `partial[2]/sum<.01` FAIL = preserved
    PRE-EXISTING negative (mono-legacy), NOT a new regression.
- NEW independent gate `checks/dsp_gate.c` (real wrapper, irregular blocks, PCM fixtures):
  `pass=2 xfail=4 fail=0`. XFAIL labelled: init-third-harmonic (P06/P07),
  block-size-invariance (P02), smoother-settles (P02), true-stereo (P09).
  Fixtures: `work/dsp-stage/01/fixtures/init-{sine-b240,sine-b241,sine-b1,sine-b512,bright-b240,morph-b240}.f32`,
  `note-release-b240.f32` (48 kHz; schedule/normalization in gate source).
- Control inventory: 85 `ControlId` variants; MISSING `OscBPosition` (B aliased to
  OscAPosition), MOD rows unindexed (8 rows × 4 fields recorded as `ModRoute{row,field}`),
  duplicate bindings LfoOn/LfoPower + LfoShape/LfoMenu. Coverage: `docs/control-coverage.tsv`
  (148 rows). All inert at P01.
- Factory recovery: staged `assets/factory/tide-tuned-20261129.json` (5 tuned frames +
  13 presets) verified against `latest/`; runtime seed `tide-original` untouched.
  See `docs/factory-recovery.md`.
- Files changed (P01): `checks/dsp_gate.c`, `docs/dsp-progress.md`,
  `docs/control-coverage.tsv`, `docs/factory-recovery.md`, `assets/factory/tide-tuned-20261129.json`.
  No DSP/UI behavior changed.
- Known defects carried forward (audit P0): block-rate smoother/LFO; active-keys Mutex in
  RT; note token/generation ignored + lane prefix bug; RT trace/notifier in callback;
  wrapper blocking locks/state handoff; observer generation/rate/gap + mono tap.
- Blockers: ASIO build (asio-sys offsets, no SDK) = BLOCKED; native Windows hardware /
  DAW / embedded-editor = UNVERIFIED (Wine ≠ hardware).
- Next: `prompts/02_pure-engine-extraction-and-sample-accurate-timing.md`.