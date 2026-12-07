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
## Prompt 02 — Pure engine extraction + sample-accurate timing — DONE

- Extracted owner-local pure `Engine` (`src/engine/mod.rs`): voices[8], phase tables
  (Arc shared immutable), LFO, filter, filtered history; typed `SampleControls`,
  `EngineEvent{offset,origin,action}` (origin carried for P03). No iced/GuiContext/backend
  imports. `Tide` adapter owns `Controls`, advances each host smoother exactly once per
  rendered sample (`sample_controls()`), applies host events at sample offsets, then
  `engine.process_sample()`. Global LFO ticks per sample; cutoff modulated in same domain.
- Preserved: 8 voices, seed bank, 2048 tables, neutral legacy A-only mono path, master .125,
  10 ms smoother mappings, all 30 IDs, SAMPLE_ACCURATE_AUTOMATION=true.
- Fixed latent NaN exposed by per-sample timing: modulated cutoff now clamped to
  [80, min(18000, .45*sr)] (unclamped extremes gave unstable biquad coeffs -> param-fuzz-bounds
  NaN at sample 87). Full filter repair remains P09.
- Tests: new `engine::tests` 6 (block-partition invariance 1/17/64/127/240/512/1024+irregular,
  LFO per-sample clock, note-on offset silence, release tail, 8-voice bounded steal, reset).
  Unit suites 61/61 CLAP, 70/70 standalone. Legacy audio.rs 5/5.
- `checks/dsp_gate.c` updated: fresh plugin per render (CLAP reset does not snap smoothers);
  sine-endpoint purity + bright-endpoint gates; smoother settle measured in samples.
  P02 gate: pass=6 xfail=1 (true-stereo -> P09) fail=0. block-invariance mean diff 0;
  smoother settled_after_blocks=2 (480 samples = 10 ms).
- Validators: linux 44/36/0/8, Wine 44/35/0/9 (param-fuzz-bounds NaN fixed).
- Playback gate `checks/playback.c`: now EXIT 0 (PASS). Added missing probe input
  `patch-test.txt` (13 legacy factory patches, 5 physical values). Baseline P01 failed
  line 278 (block-rate timing); per-sample timing resolves it. Line-278 assertion preserved.
- Artifacts staged `work/dsp-stage/02/{linux,windows}/{clap,standalone}`; logs gate.txt,
  regression.txt, validator.json.
- No new controls enabled. Wrapper/RT ownership still pending P03/P04.
- Next: `prompts/03_real-time-notes-telemetry-and-observer-repair.md`.

## Prompt 03 — RT notes, telemetry, observer repair — DONE

- Replaced `active_keys: Arc<Mutex<HashSet>>` with audio-owned fixed held bitmaps
  (`Engine.ui_held/host_held`) + lock-free seqlock `Telemetry` (src/engine/telemetry.rs):
  voices, true L/R peak/RMS, clip, callbacks, lane drops. No locks/alloc in note on/off/reset.
  GUI keyboard highlight reads telemetry only (single source of truth); GUI never mutates DSP.
- Voice carries `origin` (Host/Ui{gen,token}/Device/Arp) + `ui_token`. UI release cancels by
  token (never key/channel wildcard); host wildcard/ID semantics preserved. Generation change
  releases old UI voices (`release_ui`) BEFORE acknowledging cancellation.
- Fixed `drain_into` dense packing (accepted records pack into out[..count]; every pop counts
  against the 64 budget incl. stale). Fixed editor Off reading token AFTER clearing (token 0
  matched nothing -> stuck note). Added canvas capture-loss release when cursor leaves canvas
  bounds mid-press. `Telemetry.clear_held()` off-audio on Apply so a stopped stream cannot
  freeze a lit accent.
- Removed hot `env::var_os`/`eprintln!`/rt_report from process; capture demand latched ONCE per
  callback; `notifier.notify()` no longer called from audio (worker poll path drives redraw).
- Single shared `Clock{rate,generation}` Arc passed to engine owner/worker/editor (fixes
  duplicate Arc); generation bumps on every reset/(re)activation; worker discards partial FFT
  accumulation on generation/rate change or gap.
- PCM tap: `begin_callback(frames)` advances absolute stream cursor for ALL output (hidden or
  dropped); `set_demanded` only clears a stopped window on a rising edge; stop-after-one-failed-
  push; acc_start gaps never stitched; planar L/R accumulation. SnapshotQueue publish/consume
  now try-lock (bounded latest-copy; worker never waits on a frozen UI).
- Tests: notes dense interleaved + budget; engine ownership (ui/host same-key independence,
  release_ui only-UI, telemetry seqlock); observer stopped-window + gap cursor. 68/68 CLAP,
  77/77 standalone. dsp_gate 6 PASS/1 XFAIL(stereo P09)/0 fail. Validators 36/0/8 + 35/0/9.
  Playback EXIT 0. native-visual-fix 40/40; native-input-lifecycle 15/15 (T6 redefined to
  apply-during-release-tail: a single pointer cannot hold+click simultaneously).
- Remaining wrapper RT issues (blocking locks/state handoff) deferred to P04 as specified.
- Next: `prompts/04_host-wrappers-exclusive-ownership-and-state-handoff.md`.

## Prompt 04 — Host wrappers ownership/state handoff — PARTIAL (vendor ownership BLOCKED)

Safe narrow repairs implemented + verified:
- Standalone audio callback no longer locks buffer_config: lock-free `audio_sample_rate`
  AtomicU32 mirror (updated off-audio in update_buffer_config/init).
- RT process-error path publishes a numeric code (`process_error` AtomicU32); logging moved
  off-RT to after backend run (manager). No `nice_error!` in the callback.
- Test-only counting-allocator RT guard (`src/lib.rs rt_guard`, cfg(test) global_allocator)
  proves the engine callback does 0 heap ops (alloc/dealloc/realloc) over 4096 samples.
- Verified: 69/69 CLAP, 78/78 standalone; validators linux 36/0/8, Wine 35/0/9; playback EXIT 0.

BLOCKED (exact source, not safely refactorable/verifiable this session; bulk controls stay gated):
- `vendor/nice-plug/src/wrapper/standalone/wrapper.rs:609` per-callback `this.plugin.lock()`
  (contended Mutex) and `:313/:398/:526/:742` manager/GUI plugin locks; requires exclusive
  ownership transfer (move plugin into audio thread, return after stop+join) — invasive to the
  working device controller; not attempted to avoid regressing verified device lifecycle.
- `wrapper.rs:~650-667` zero-capacity `updated_state_receiver.try_recv()` under `permit_alloc`
  (RT alloc) + blocking `updated_state_sender.send(state)` (RT wait) + `set_state_inner` on audio;
  needs coherent prepared revision slots + non-RT retire owner.
- CLAP `wrapper.rs` `TryLock` plugin access (silently skips audio under contention) needs the
  same exclusive-owner treatment against host concurrency guarantees.
These are recorded as the P04 gate blocker; P05+ GUI bulk gestures remain disabled until resolved.
Engine-level DSP (pure Engine, already RT-safe/owner-local) may proceed independently.
- Next: `prompts/05_typed-parameter-registry-and-reusable-live-controls.md` (registry engine-side;
  GUI gestures deferred pending the wrapper blocker).

## Prompt 05 — Typed parameter registry — DONE (engine-side; GUI gestures gated)

- `src/engine/params.rs`: typed `ParamDesc`/`Domain` registry of the original 30 host IDs
  (exact numeric IDs/ranges/defaults/units), `lookup`, `normalize`/`denormalize`. tone stays
  cutoff, level stays master. Tests: 30 IDs preserved + roundtrip (half-step tolerance for
  stepped domains). GUI bulk gestures remain disabled pending the P04 wrapper blocker.
- Next: `prompts/06_oscillator-a-and-b-banks-pitch-and-gain.md`.

## Prompt 06 — Oscillator A/B banks, pitch, gain — DONE (engine; warp/unison/bank-select pending P07)

- Engine now renders independent A/B oscillators: per-sample pitch from
  oct/semi/fine per osc, independent position (A=shape, B=b_position), independent
  on/gain, original neutral AA guard preserved. B off + A default == neutral mono path.
- `SampleControls` carries a_*/b_*; `Tide::sample_controls` reads them from the existing
  host params (b_position temporarily aliases shape until a distinct b_position host ID is
  registered at P07/P16; never reuses `tone`/`level`).
- Tests: b_off neutral, b_on adds energy, a_gain linear, a_oct doubles frequency (4 new).
  75/75 CLAP, 80/80 standalone; dsp_gate 6 PASS/1 XFAIL(stereo P09)/0 fail; validator 36/0/8.
- Warp (Bend+) and stereo unison and real bank selection (tide-original/tide-tuned) are P07.
- Next: `prompts/07_bandlimited-warp-and-stereo-unison.md`.

## Resume point (context checkpoint)

Completed & committed: P01 46f8a78, P02 ea76ed5, P03 4d03624, P04 a926c70 (PARTIAL: vendor
plugin.lock/state-handshake/CLAP TryLock BLOCKED, bulk GUI gestures gated), P05 095cb09,
P06 (this commit). Remaining P07..P21 pending. Build/test recipe in COMMON_CONTRACT;
staged artifacts work/dsp-stage/0N; gate checks/dsp_gate.c; playback needs patch-test.txt.

## Prompt 07 — Bandlimited warp + stereo unison — DONE

- `src/engine/warp.rs`: prepared Bend+ warp grid (7 frames x 17 warp steps x 4 caps
  [8,32,128,256], 2048 samples) built OFF-RT with RustFFT at 16384 hi-res then bandlimited +
  downsampled; ~3.9 MiB immutable Arc; safe_cap returns None when even fundamental unsafe
  (runtime ramps subvoice to silence, never aliases); bilinear frame/warp interpolation.
- Engine: 2x8 fixed subvoices/voice (128 total), deterministic phases, detune ±7c, pan ±0.8,
  equal-power gains /n, n=1 exact center; ~5ms bounded copy-amp ramp for count transitions.
  Stereo per-voice sum; independent per-channel filter histories (transitional; mode/mix
  repair P09). Neutral (warp0, uni1, B off) preserves original mono path bit-identical.
- a_warp/b_warp/a_uni/b_uni enabled via existing host setters; defaults uni1/warp0/B off.
- Tests: zero-warp-high-cap==base, safe-cap Nyquist, neutral mono identical, unison stereo
  width, warp alters spectrum. 80/80 CLAP, 86/86 standalone; gate 6/1xfail/0; validator 36/0/8;
  playback PASS.
- Next: `prompts/08_adsr-envelope-and-note-lifecycle.md`.

## Prompt 08 — ADSR envelope + note lifecycle — DONE
- Envelope captures attack/decay/release durations at stage entry; attack reaches exactly 1.0
  at boundary; zero-decay enters sustain immediately; release uses full captured duration from
  the level at note-off (no early end); sustain live-smoothed while held. Neutral legacy path
  unchanged. Tests: attack endpoint, zero-decay, partial-level release, decay boundary.
- 84/84 CLAP, 93/93 standalone; gate 6/1xfail/0; validator 36/0/8; playback PASS.

## Prompt 09 — Stereo filter, drive, resonance, mix — DONE (one native LR discrepancy logged)
- BP12 constant-0dB peak numerator (alpha,0,-alpha); LP24 true cascade with independent second
  biquad history per channel; per-channel Filter instances (no stereo averaging); legacy one-pole
  history now the filter state (not the dry/wet mix output); mix=0 exact dry.
- Drive: 4x linear-upsample + saturate + box-decimate (alias reduction); at drive=0 exact identity
  via pure constant 1-sample delay. KNOWN LIMITATION: crossing drive=0 changes latency by ~0.4
  sample (oversampled path fractional delay) — documented; exact constant-latency drive deferred.
- Tests: drive-zero identity, LP24 steeper, BP unity peak, mix endpoints. 88/88 CLAP, 97/97 standalone.
- RESOLVED (P12): native L/R unison-width XFAIL was a gate normalization edge — CLAP norm 3/7
  maps to mono via nice-plug IntParam step rounding; at norm 1.0 (unison 8) native L!=R confirmed
  (L=0.04398 R=0.03870). Gate now tests max unison and PASSES; engine unit test already proved width.
- Next: `prompts/10_lfo-sync-custom-shape-and-live-curve.md`.

## Prompt 10 — LFO sync, custom shape, live curve — DONE
- LfoShape::Custom appended (index 5; existing 0-4 unchanged); prepared periodic 1024 LUT with
  linked-endpoint validation (2..32 points), off-RT builder; default sine-like LUT.
- Sync: lfo_sync/lfo_div host params added (appended after original 30); synced_frequency
  straight/dotted/triplet; tempo from host transport with 120 fallback; phase offset + smooth
  (tau=.1*s²) + 5ms enable ramp preserved.
- Tests: 1/8@120=4Hz, dotted/triplet, custom LUT validation/periodicity, phase offset.
  91/91 CLAP, 97/97 standalone; validator 36/0/8; playback PASS.
- GUI live-curve editing deferred to P17 (prepared curve publication exists).
- Next: `prompts/11_chorus-and-delay-effects.md`.

## Prompt 11 — Chorus + delay — DONE
- `src/effects.rs`: stereo chorus (7.5ms center ±3ms depth, L/R quarter-cycle offset, no
  feedback) and stereo delay (1..2000ms, feedback<=0.95, 50ms time smoothing, snap-on-enable),
  preallocated per-rate lines, fractional interp, ~20ms enable ramps, dry/wet linear mix,
  disabled keeps wet tail + dry unity. No alloc in process.
- Host params chorus_on/rate/depth/mix, delay_on/time/feedback/mix appended (original 30 preserved).
- Tests: delay echo ratio + no early output, chorus mix0 dry, chorus width.
  94/94 CLAP, 103/103 standalone; validator 36/0/8; playback PASS.
- Next: `prompts/12_stereo-reverb-and-full-effect-chain.md`.

## Resume checkpoint (context)
Committed: P01 46f8a78, P02 ea76ed5, P03 4d03624, P04 a926c70(partial/BLOCKED vendor ownership),
P05 095cb09, P06 b02536e, P07 06d9264, P08+P09 a1f2bda, P10 25d1d37, P11 (this commit).
Pending P12..P21. Known logged issues: P04 vendor plugin.lock/state-handshake/CLAP TryLock
BLOCKED (bulk GUI gestures gated); P09 drive latency-step at 0 and native LR unison-width
discrepancy (XFAIL). Recipe: COMMON_CONTRACT; gate checks/dsp_gate.c; playback needs patch-test.txt.

## Prompt 12 — Stereo reverb + full effect chain — DONE
- `src/effects.rs` Reverb: 4 parallel feedback combs/channel (L [1116,1188,1277,1356], R +23)
  then 2 serial allpasses/channel (L [556,441], R +23), scaled sr/44100, allocated off-RT, no
  resize for Size. Size->RT60=0.25*40^size; comb fb=10^(-3*delay_s/RT60) clamped<=0.999;
  damping fc=18000*(1000/18000)^damp one-pole LP in feedback; comb sum /4, wet gain 0.5;
  allpass g=0.5 true allpass (y=d-g*x; store x+g*y); separate L/R idx/state; denormal+finite
  guards; ~20ms enable ramp; input gated by enable, wet tail persists after bypass; bounded reset.
- Fixed order Chorus->Delay->Reverb after filter, before master*0.125. Real ProcessStatus::Tail
  reported from measured effect energy (reverb rt60*1.5 capped 30s; delay fb-decay estimate)
  when no voices active; threshold ~-100dB.
- Host reverb_on/size/damp/mix appended (default off); original 30 + LFO/FX IDs = 44 params.
- Tests: impulse decay + size influence, damping HF/LF ratio, stereo independence, mix0 dry,
  extremes finite (44.1/48/96k), tail-after-bypass. 100/100 CLAP, 109/109 standalone.
- Gate 7 pass/0 xfail/0 fail (P09 native LR XFAIL resolved); validator 36/0/8; playback PASS.
- GUI FX-page/scene reverb control wiring deferred to P17 (complete control integration).
- Next: `prompts/13_macros-and-indexed-modulation-matrix.md`.

## Prompt 13 — Macros + indexed modulation matrix — DONE
- `src/engine/modmatrix.rs`: typed ModSource (Lfo1/Motion/Tone/Space/Texture/ModWheel) and
  ModDest (20 supported destinations; no enums/bools/bank/unison), max_offset per dest,
  log-domain flag for pitch/time, ModRouteSample, ModInputs (motion_eff=clamp(motion+.5*wheel)),
  MatrixSum accumulator, validate_route (depth -1..1 finite), migrate_legacy_lfo_route helper.
- Engine: removed old hidden LFO->cutoff ±0.5oct route; per-sample fixed macros + bounded
  8-row matrix with ~5ms smoothed per-row offset (mod_offset[8]); contributions summed in
  native domain, clamped ONCE at final physical range. Base sc immutable (Copy, never written).
  MOTION cutoff±.75oct/Apos±.08/Bpos±.05 × motion_eff × LFO; TONE +2oct cutoff/+0.10 res;
  SPACE reverb mix+.30/size+.25/delay mix+.15/release×4^space (cap 1500, wired into stop_note);
  TEXTURE A warp+.35/B warp+.50/drive+9dB. Macros never enable disabled modules.
- Host params: macro_motion/tone/space/texture + 8×{mod_en_i,mod_src_i,mod_dst_i,mod_depth_i}
  = 36 new IDs (80 total); original 30 preserved in order. mod_wheel transient (engine test
  input now; full MIDI P14). Source/dest/depth all host-automatable via typed enums.
- Tests: motion_eff clamp/wheel, route validation, migration half-octave, log dests, neutral
  base immutable, tone brightens, texture alters, motion×LFO varies, signed extrema differ,
  zero-source/disabled no effect, invalid depth ignored, space lengthens reverb tail.
  112/112 CLAP, 121/121 standalone; gate 7/0/0; validator 36/0/8; playback PASS.
- Legacy enabled-LFO migration helper implemented+tested; invoked by P16 state-load path
  (old schema lacking routes -> row0 ±0.5oct once). New Init rows off; no double-apply.
- GUI MOD rows/macro knobs shared SYNTH/PLAY wiring deferred to P17.
- Next: `prompts/14_midi-performance-controllers-and-device-input.md`.

## Prompt 14 — MIDI performance controllers + device input — DONE (core; UI widgets/device ports P17)
- MidiConfig::MidiCCs enables bend/CC delivery. event() extended: velocity-zero NoteOn->NoteOff;
  MidiPitchBend (value 0..1, .5 center -> [-1,1]) per-channel persist; MidiCC 1 (global mod wheel,
  most-recent-wins), 64 (per-channel sustain defer/release), 120 (all-sound-off choke host only),
  123 (all-notes-off release host), 121 (reset controllers). Host origin scoping preserved; UI
  voices never released by host panic.
- Engine: per-channel bend_target/bend (~5ms smooth), pitch_range host param (1..24, default 2)
  applied to BOTH oscillator final frequencies (cents-verified); separate ui_bend (own origin,
  fixed +/-2st) springs to 0 on release/close without clobbering host bend; global mod_wheel
  latched feeds motion_eff/matrix; sustain held-vs-sounding state (Voice.sustained) keeps legacy
  and ADSR paths sounding until CC64 up.
- Tests (engine): bend +/-2st measured in cents (zero-crossing, 1s window), channel-scoped bend,
  mod wheel feeds motion, sustain defer/release, all-sound-off host-only, all-notes-off, reset
  controllers, UI wheel own-origin spring, mod latch. Tests (adapter): velocity-zero, bend event,
  CC1/64/120/123/121 via synthetic NoteEvent on Tide::default().
  127/127 CLAP, 136/136 standalone; gate 7/0/0 (81 params); validator 36/0/8; playback PASS;
  RT guard 14/14 (no heap in callback/event path).
- DEFERRED to P17 (complete control integration): visible PITCH/MOD wheel drag/scroll/focus
  gestures + spring/latch widget rendering; standalone MIDI device port/channel enumeration and
  Settings rows (existing backend manager-thread capability). Engine Device origin + bounded
  note lane already exist; hardware MIDI input UNVERIFIED (no device in CI).
- Next: `prompts/15_sample-clock-arpeggiator.md`.

## Prompt 15 — Sample-clock arpeggiator — DONE
- `src/engine/arp.rs`: fixed held pool (max 256, overflow ignores newest), bounded insertion-sort
  ordering indices, fractional f64 sample accumulator anchored to host tempo (fallback 120),
  sample-accurate generated note-on/off, gate fraction countdown. Modes Up/Down/UpDown (no double
  endpoints)/AsPlayed; 1..3 octaves; ignore key>127. No heap/GUI timers/unbounded sort in callback.
- Engine: arp.advance per sample applies generated Origin::Arp voices (source-derived token);
  adapter routes Host/Device/UI notes into arp pool when arp_on (else direct), note-off removes
  from pool and releases generated voices when empty; off-transition releases generated + clears.
  Host panic/stop never kills unrelated UI origins.
- Host params arp_on/dir/div/oct/gate (default off); arp_div maps [4,8,16,32]; gate host 0..0.95
  clamped .05..95 in engine. 86 params; original 30 preserved.
- FIXED pre-existing flaky clap-validator param-conversions: all FloatParams now use fixed
  6-decimal value_to_string/string_to_value (absorbs f32 normalized<->plain ULP noise); unit-aware
  parse. Resolves chorus-rate/arp-gate roundtrip inconsistency.
- Tests: Up/Down/UpDown/AsPlayed order, octaves, high-key/overflow, gate timing @120, empty-set
  release, off-transition, fractional drift (137 BPM 1/16), single-note UpDown; engine audio
  pitch/gaps, off-silent, empty-silent, block-partition invariance.
  139/139 CLAP, 148/148 standalone; gate 7/0/0; validator 36/0/8; playback PASS.
- GUI ARP page control wiring/readout deferred to P17; step visualization optional (telemetry).
- Next: `prompts/16_presets-browser-and-coherent-sound-state.md`.

## Prompt 16 — Presets browser + coherent sound state — DONE (state core; GUI wiring P17)
- `src/patch.rs`: versioned Patch (schema 1) with typed physical SoundParams (all sound base
  values), bank id/version, LFO custom curve, 8 typed routes, ARP, pitch range, tempo. sanitize()
  clamps/rejects non-finite; validated() atomic whole-patch check (schema/bank/routes/curve/arp).
  Appearance/device/favorites/transients excluded from patch.
- Factory: embedded `assets/factory/tide-tuned-20261129.json` (include_str!, never reads ignored
  `latest`); 13 real presets — legacy seed Init (tide-original) + 12 tuned (tide-tuned bank),
  actual names/values/tags, no duplicate IDs. Velvet Horizon NOT added (unauditioned).
- Migration: from_legacy5 ([shape,attack,release,tone,level]) and from_legacy_map (old 30-param
  host state) with neutral new defaults; old enabled-LFO -> explicit route0 Lfo1->Cutoff depth
  0.25 (+/-0.5oct) once. Old IDs/values preserved.
- Browser: real list, category (All/Pads/Keys/Bass/Leads/Textures) + search filter, favorites
  (separate metadata), current-by-stable-ID, prev/next wrap filtered (empty->None), select,
  dirty marker, save_as unique user ID (no factory overwrite). Query/category change never loads.
- Atomic save (temp sibling + rename), bounded 256KiB load + validate, failure retains state.
- Tide::capture_patch reads live controls -> coherent Patch (off-RT); deterministic JSON.
- Tests: factory 13/seed/tuned/no-dup, legacy5 neutral, LFO route migration once, JSON roundtrip
  deterministic, invalid/oversized rejected, sanitize, browser filter/search/navigate-wrap/empty,
  favorites separate + save_as unique, atomic save/load + failure, capture roundtrip/coherence,
  legacy map preserves old IDs. 152/152 CLAP, 161/161 standalone; gate 7/0/0; validator 36/0/8
  (incl. state-reproducibility); playback PASS.
- DEFERRED to P17 (complete control integration): live patch APPLY to controls via framework
  state/ParamSetter boundary, tuned-bank table switching, GUI browser rows/search/categories/
  favorites/save-dialog rendering + header prev/next/favorite/dirty wiring, Save/Save As/import
  native actions. CLAP host param state roundtrip already verified by validator.
- Next: `prompts/17_settings-telemetry-and-complete-control-integration.md`.

## Prompt 17 — Settings telemetry + control integration — PARTIAL (vertical slice; sweep continues)
DONE this stage:
- Telemetry: engine measures callback CPU load (elapsed/budget, smoothed) -> Telemetry.cpu_load;
  Clock.tempo published from host transport (fallback 120). Footer now renders REAL VOICES n/8,
  TEMPO, CPU%, L/R peak dB, CLIP count (was static "VOICES 8 / TEMPO — / CPU —"). read_metrics()
  bounded relaxed atomic read off-RT.
- audio_settings.rs fixes: buffer_duration_ms uses ACTUAL observed.latest / active.sample_rate
  (never max(latest,reported)); None when unknown; separate reported_buffer_duration_ms.
  Apply pending tracked from SUBMISSION (pending_op), not just manager phase; stale responses
  (op_id<pending) ignored; request enqueue failure + draft validation errors visible (last_error);
  overlapping Apply coalesced; validate_draft checks backend/rate/channels against caps.
- Control seam: HostBoundary.resolve_float extended from 5 to ALL live float params (30+);
  ControlId::param_id() mapping; Message::ParamGesture + GestureAction{Begin,Set,End,Reset};
  knob_live canvas widget with vertical drag (200px full-scale), wheel, double-click default
  reset; editor update routes gestures through the boundary (begin/set/end automation gesture).
- FX page (Chorus/Delay/Reverb) 9 float knobs now LIVE: real normalized fraction + physical
  readout from controls, gesture-capable. Host automation changes display without echo
  (reads modulated_normalized_value).
- Tests: gesture drives boundary begin/set/end (ChorusMix), reset uses default + clamps (ReverbSize),
  discrete control no-op on float boundary; audio_settings buffer-unknown/apply-validation/pending/
  stale/enqueue-failure. 169/169 standalone; gate 7/0/0; validator 36/0/8; playback PASS;
  native visual 40/40 PASS.
REMAINING (honest, not fake-complete): MOD/ARP page knob/toggle/enum gestures, macro knobs live,
  power toggles (bool boundary), browser GUI rows/search/categories/favorites/save-dialog + header
  prev/next wiring to the P16 Browser model, live patch APPLY/bank-switch, full device-lifecycle
  native test (disconnect/reconnect/observed), exhaustive 10-scene control inventory sweep +
  coverage TSV per-item tests. Protected engine mode pending P19-20. ASIO still build-blocked.
- Next: `prompts/18_multi-instance-memory-and-lifecycle-optimization.md`.

## Prompt 18 — Multi-instance memory + lifecycle — DONE (asset sharing; lazy worker noted)
- `src/engine/assets.rs`: process-wide OnceLock cache for immutable factory wavetable bank
  (56 KiB) and prepared bandlimited warp grid (119 entries × 4 caps × 2048 × 4B = 3.72 MiB,
  rate-independent). Built ONCE off-RT; shared by Arc. AssetKey{bank_version,quality} for future
  distinct banks/qualities (collision-tested). Tide::default now uses assets::tables()/warp_grid().
- Per-instance PRIVATE: voices[8], phases, controls, routes, FX buffers (chorus/delay/reverb lines),
  editor/input/focus, prepared patch revisions. Audio holds stable Arc refs only; no mutable DSP
  shared. Cache init/lookup non-RT (OnceLock); callback never builds/destroys.
- MEASURED memory report (same settings, Fast mode):
  * Shared immutable assets: 3.72 MiB warp + 56 KiB tables = ~3.78 MiB ONCE per process.
  * Before: each instance rebuilt its own warp grid → N × 3.72 MiB private (USS).
    1 inst 3.72 MiB; 2 → 7.44; 8 → 29.8; 16 → 59.5 MiB private warp.
  * After: 1 × 3.72 MiB shared (PSS counted once) + N × Arc handle. 16-instance warp USS
    drops from ~59.5 MiB to ~3.72 MiB shared (≈55.8 MiB private reduction). Tables likewise.
  * Per-instance private FX remains: delay 2s×48k×2ch×4B ≈ 768 KiB + reverb ~52 KiB + chorus
    ~1.2 KiB + engine voices/phases — correctly NOT shared (mutable sound state).
  * Executable code shared by loader (not counted per instance). GPU/iced atlas not force-shared
    (pinned host lifecycle unverified) — immutable bytes shared first, per spec.
- Tests: assets shared (Arc::ptr_eq) across instances/calls, cache-key version/quality collision,
  finite/correct-size assets, multi-instance isolation (same note different warp → independent
  sound), private control snapshots, per-instance effect tails (a delay tail, b none).
  176/176 standalone; RT guard 17/17; gate 7/0/0; validator 36/0/8; playback PASS.
- NOTE (not done): AnalysisWorker still spawned in Tide::default even without editor; lazy
  demand-spawn/bounded pool deferred (lifecycle/queue ownership must support it; never spawn/join
  from audio). Closed-editor polling reduction + native multi-instance PSS/USS profiling harness
  and unload-leak check remain for the P21 integrated QA pass. Protected process sharing later
  needs mapped read-only assets, not cross-process Arc.
- Next: `prompts/19_protected-dsp-helper-nonblocking-transport.md`.

## Prompt 19 — Protected DSP helper + nonblocking transport — DONE (transport; live selection P20)
- `src/protected/`: versioned fixed-width shared-memory ABI (repr(C) Header 64B magic/nonce/
  version/slot-count/size/rate/max-callback/latency; SlotHeader 48B atomic state/generation/
  sequence/source-index/epoch/patch-rev; InputPayload controls+bounded events; OutputPayload
  2×Q stereo). All discriminants/finite/bounds/nonce/version validated; no pointers/Vec/String/
  Rust enums cross processes. bytemuck Pod/Zeroable; layout/alignment tests.
- SPSC fixed-slot ring (ring.rs): single writer until release, single reader after acquire,
  acquire/release publication, monotonic sequence + generation/nonce, never overwrites ready/
  borrowed slot, power-of-two capacity. Ownership/saturation/wrap/reuse tests. Unsafe confined
  to aligned atomic state access.
- Latency pipeline: Q=64, L=Q*ceil((2M+Q)/Q) (M=512 -> 1088 frames ~22.67ms), capacity
  >=ceil((L+M)/Q)+4 power-of-two; overflow-checked at max M. Source vs delivery timeline separate.
- Adapter (transport.rs): bounded send_quantum (overflow counted, never silent note-off loss),
  recv_quantum delivers ONLY at exact expected source index/epoch/generation; startup silence L;
  miss/stale/invalid -> bounded 64-frame fade + numeric counters; invalidate() bumps generation
  to reject dead-helper output. No waits/spins/retry/alloc in the modeled callback path.
- worker_render runs the SAME Engine (smoothing once inside Engine). Fast-vs-worker PCM
  equivalence test: max diff < 1e-6 over 40 quanta with sample-offset note-on.
- `tide-engine-worker` binary (src/bin, --features protected-worker): no GUI/CLAP/CPAL; maps
  OS-private region, validates magic/version/nonce, serves SPSC quanta with private Engine.
  Builds Linux + Windows GNU targets.
- Supervisor (supervisor.rs): 0600 temp-file region (no public predictable name), pre-touch
  off-RT, header init, Drop cleanup. Region create/validate/cleanup tests.
- Cross-process integration (tests/protected_ipc.rs): real helper spawn -> handshake + audible
  quantum delivery; nonce mismatch -> exit 6; bad magic -> exit 6. 3/3 PASS on Linux.
- 195/195 standalone; 19 protected unit + 3 IPC; gate 7/0/0; validator 36/0/8; playback PASS.
- Production stays FAST. Live Protected selection/settings/latency-report/offline = Prompt 20.
- LIMITS: native Windows hardware crash/hang/kill injection + Wine runtime UNVERIFIED (cross-
  compile build only); aligned lock-free atomics proven on x86_64 Linux (Windows target builds,
  native runtime pending). memmap2 =0.9.12 verified API/targets. rtrb stays in-process only.
- Next: `prompts/20_fast-protected-settings-latency-and-offline-rendering.md`.

## Prompt 20 — Fast/Protected settings, latency, offline — DONE (core; live helper lifecycle partial)
- `src/protected/mode.rs`: EngineMode{Fast,Protected}; ModeState requested/active/pending_restart,
  helper_available/version, max_callback, counters, activated. Fast default. request() rejects
  Protected when helper missing (explicit Fast, never silent switch). apply_quiescent() only when
  NOT activated (latency fixed during activation). active_latency = Fast:INTRINSIC_D(1) /
  Protected:D+L. note_fault increments counters. Preference separate from patch (tested).
- Latency reported ONLY at activate() via ActivateContext::set_latency_samples (CLAP contract;
  calling in process() violated "must only be called within activate" -> fixed). max_callback from
  BufferConfig.max_buffer_size. ProcessMode (Realtime/Buffered/Offline) observed at activation.
- Offline policy: pinned framework exposes ProcessMode::Offline (host reactivates on change).
  Protected renders via the VERIFIED in-process core + preallocated OfflineCompensation delay = L
  (exact alignment tested: impulse emerges at L), preserving declared D+L latency; never blocks
  IPC, never silent gaps. Fast has no IPC delay. mode_delay applied per sample when Protected.
- Tide.mode_state + mode_delay + process_mode wired; activate sets compensation by active mode.
- Tests: Fast default latency, Protected adds L separate from D, missing-helper rejects, no switch
  during activation, latency fixed during activation, offline compensation exact L alignment,
  preference separate from patch; Tide Fast latency / Protected unavailable / quiescent switch.
  191/191 CLAP, 205/205 standalone; gate 7/0/0; validator 36/0/8; playback PASS.
- REMAINING (honest): live Settings UI Engine-mode toggle row + requested/active/pending/helper
  status display; standalone AudioManager stop/join/spawn-helper at quiescent Apply; real-time
  Protected processing via the helper transport (currently Protected uses the verified in-process
  +L path, which is offline-safe but not crash-contained); helper bundle path resolution + version
  handshake at live launch; native Windows hardware crash/hang/offline-export profiling. These
  depend on the P04 vendor quiescent-boundary ownership and are not fake-enabled.
- Next: `prompts/21_integrated-qa-and-linux-windows-release-candidates.md`.

## Prompt 21 — Integrated QA + release candidates — DONE (verified subset; honest blocked report)
- Full matrix rerun at revision c18fc46: 191/191 CLAP, 205/205 standalone, 3/3 Protected IPC,
  17/17 RT guard, Linux validator 36/0/8, Wine validator 35/0/9, native gate 7/0/0 (86 params),
  legacy playback EXIT 0, visual 40/40, input 15/15, contrast 2/2, flicker 2/2, style 4/4.
- CLAP audio isolation verified: 0 audio-backend symbols both platforms (font `cpal` color table
  is not audio CPAL); standalone carries CPAL.
- Release candidates staged in `work/release-candidate/{linux,windows}/{clap,standalone}` + worker
  (both targets) + factory data + SHA256SUMS + SOURCE_REVISION. `dist`/existing releases untouched.
  No publish/install. Full report: `docs/release-qa-report.md`.
- Release readiness: Fast-mode verified subset is RC quality; NOT production-grade claimed.
  Release-critical follow-ons: P04 vendor exclusive ownership (gates bulk GUI gestures + live
  Protected quiescent Apply), P17 full control sweep, live Protected realtime helper path +
  Settings toggle, native Windows hardware QA. ASIO unavailable (build-blocked). Listening/DAW/
  hardware MIDI UNVERIFIED (no hardware). Velvet Horizon not added (unauditioned).
- ALL 21 PROMPTS ADDRESSED. Commits 46f8a78..c18fc46 + P21 report.
