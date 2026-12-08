# Serum 2 Factory-Preset Parity — Program Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tide natively parses `.SerumPreset`, ships all 626 Serum 2 factory presets, and plays them at ~95% Serum fidelity with full editing UI.

**Architecture:** Patch-driven core (immutable `Arc<RenderPatch>` swapped off-RT) + one modulation core + runtime content registry + FX framework; parity phases layer engines onto it; existing 146 host params remain a stable façade, ~80 performance params appended.

**Tech Stack:** Rust 2024, vendored nice-plug/iced; new pure-Rust deps: `ciborium`, `ruzstd`, `claxon`, `arc_swap`; existing `serde_json`, `rustfft`.

**Spec:** `docs/superpowers/specs/2026-12-08-serum2-parity-design.md` (approved design; the spec is the binding authority).

**Program structure:** this master plan pins cross-phase decisions. P0 and P1 are detailed here (Tasks 1–9). Each later phase (P2a…P14) begins by expanding its charter below into its own bite-sized plan at `docs/superpowers/plans/<date>-serum2-p<N>.md` (writing-plans skill), committed before implementation. One phase per prompt; never start a phase with the previous phase's gates red.

## Global Constraints (verbatim, apply to every task)

- Every cargo call: `export RUSTUP_HOME=$PWD/work/toolchain; export CARGO_HOME=$PWD/work/cargo; export RUSTUP_TOOLCHAIN=stable; export CARGO_TARGET_DIR=$PWD/work/target` (from repo root).
- Always `--locked`; if a dep change requires lock update, run once WITHOUT `--locked --offline`, then resume `--locked`.
- Native GUI harnesses run `work/target/release/tide` → build `--release` WITHOUT `--target`. CLAP lib = `--lib` (no `clap` feature). Standalone = `--bin tide --features standalone`. Worker = `--bin tide-engine-worker --features protected-worker`. Windows cross = `--target x86_64-pc-windows-gnu`; C probes via `x86_64-w64-mingw32-gcc`.
- New deps must be pure Rust (clean windows-gnu cross). No C bindings.
- RT: zero heap ops in `process_sample` (counting-allocator gate); content loads/Arc swaps off-RT only.
- Commit after each completed task (concise, repo style). NEVER push/PR. NEVER touch `dist/`, `latest/`, `gui-review/builds/`.
- Xfer audio content (tables/samples/IRs) is NEVER committed or embedded; read at runtime from Serum root (default `~/Documents/Xfer/Serum 2 Presets`, Windows `Documents\Xfer\Serum 2 Presets`, configurable in Settings). Converted preset JSON + synthetic fixtures only are committed (personal use; PROVENANCE note required).
- Baseline gates (re-verify at every phase start; green at every commit; re-baselining allowed only where a phase intentionally changes laws, documented in QA report):
  - `cargo test --locked --release --features standalone --lib` (237 at HEAD 1011f31, grows)
  - `gcc -O2 -I checks/sdk checks/dsp_gate.c -ldl -lm -o /tmp/gate && /tmp/gate work/target/release/libtide.so <outdir>` → 7 pass / 0 xfail / 0 fail
  - `x86_64-w64-mingw32-gcc -O2 -I checks/sdk checks/playback.c -o work/playback.exe` + `work/venv-x11/bin/python gui-review/repro-playback.py work/target/x86_64-pc-windows-gnu/release/tide.dll work/playback.exe` → EXIT=0
  - `work/validator-linux/bin/clap-validator validate work/target/release/libtide.so` → 0 fail; Wine: `WINEPREFIX=$PWD/work/wine-test /usr/bin/wine work/validator/bin/clap-validator.exe validate "Z:$PWD/work/target/x86_64-pc-windows-gnu/release/tide.dll"` → 0 fail
  - GUI harnesses (`work/venv-x11/bin/python gui-review/<name>.py`): native-visual-fix 40/40, native-control-gestures 8/8, native-input-lifecycle 15/15, native-preset-menu 4/4, native-style-switch 4/4, native-flicker 2/2, native-hover-contrast 2/2. Recalibrate whenever layout changes (title bar offsets: synth +13y at scale 0.5, settings +26y unscaled; `drag()` takes ABSOLUTE target y).
  - Installer `bash packaging/build-windows-installer.sh && bash packaging/test-windows-installer.sh` → 12/12 (run at P4, P14, and any packaging change).
- Release-candidate staging refresh (`work/release-candidate/` binaries + SHA256SUMS + SOURCE_REVISION=`git rev-parse HEAD`) at P4 and P14; intermediate phases refresh checksums if they rebuild shipped artifacts.
- `docs/release-qa-report.md`: append a stage section per phase.
- Serum laws come from `docs/serum2-parity-inventory.md` + `src/serum/defaults.json` (single source; phases cite them, never re-derive ad hoc).

## Review Focus (failure modes → pinning tests)

1. **Malformed/hostile preset files** (truncated zstd, lying sizes, bad magic, unknown enc, huge declared sizes) → safe `SerumError`, no panic/OOM — Task 7 tests.
2. **Missing/moved content root, spaces/non-ASCII/`../`/backslash paths** → preset loads with coverage badge + fallback, never silence/hang — P2b resolution tests + P4 badge test.
3. **RT safety under preset churn** (load/switch/evict while rendering) → counting-allocator + block-invariance gates green with churn loop — P2a RT churn test.
4. **CPU worst case** (32 voices × unison 16 × 4x oversampling × conv reverb) → graceful degradation, dropout-free at 44.1k/256 — `checks/cpu_gate.c` introduced P3, extended P9/P10.
5. **State fidelity** (host save/load mid-automation, v1→v2 migration, preset switch with held notes) → no stuck notes, façade sync, validators green — P2a round-trip tests + P4 held-note switch test.

## File Structure (locked decomposition)

| Area | Files | Responsibility |
|---|---|---|
| Parser | `src/serum/{mod.rs,ir.rs,paths.rs,defaults.json,fixtures.rs,vendor/NOTICE.md}` | container→IR, guards, path/SFZ helpers, vendored defaults |
| Core | `src/patch.rs` (v2 + v1 migration), `src/patch/convert.rs`, `src/engine/render_patch.rs`, `src/engine/content.rs` | schema, Serum→Patch conversion, immutable render snapshot, runtime content registry/loaders |
| Modulation | `src/engine/{modcore.rs,envs.rs,lfos.rs}` | one 64-slot core; 4 curved envs; 10 LFOs (replaces `modmatrix.rs` + hardwired macros at P5) |
| Osc | `src/engine/osc/{wt.rs,sub.rs,noise.rs,sampler.rs,sfz.rs,granular.rs,spectral.rs}`, `src/engine/wavetables.rs` (registry integration) | engines; WT mipmaps/warp/unison parity |
| Filters/mixer | `src/engine/filters.rs` (from `src/filter.rs`), routing in `render_patch.rs` | 2 filters, type families, per-osc routing, busses |
| FX | `src/engine/fx/{mod.rs,eq,comp,dist,delay,reverb,conv,chorus,flanger,phaser,hyper,bode,filter,utils,split}.rs` | framework + 16 effects, 3 ordered racks |
| Voicing | `src/engine/{voicing.rs,oversample.rs}` | mono/legato/porta, poly≤32, 2x/4x + latency |
| GUI | `src/editor/pages.rs` split into `src/editor/pages/{synth,play,matrix,fx,env_lfo,voicing,osc_engine}.rs` as touched; `src/editor/shell.rs` browser | per-module editors shipped with their phase |
| Factory | `assets/factory/serum2/{bank.json,PROVENANCE.md}` | 626 converted presets (embedded) |
| Tools/docs | `tools/serum/{corpus_scan.py,coverage_report.py}`, `docs/serum2-parity-inventory.md`, `docs/serum2-coverage-baseline.md`, `docs/serum2-listening-protocol.md`, `checks/cpu_gate.c` | analysis, laws inventory, coverage, CPU gate |

## Phase charters

Dependencies: P0→P1→P2a→P2b→P3→P4→{P5…P13}→P14; P5 first after P4. Each phase: TDD, gates green, commit per task, QA-report stage, advisory listening milestone.

**P2a — Patch-driven core.** Files: `src/patch.rs`, `src/engine/render_patch.rs`, `src/lib.rs`, `src/engine/mod.rs`. Interfaces: `PatchV2` (module-based serde, schema=2, v1 migration kept); `RenderPatch::from_patch(&PatchV2, &ContentRegistry) -> Arc<RenderPatch>`; `Engine::set_render_patch(Arc<RenderPatch>)` via `arc_swap::ArcSwap` (off-RT); existing 146 params write through current queue into patch; ~80 appended performance param IDs (macros 1–8, filter2 cutoff/reso, FX enables/wets, voicing, sub/noise levels — exact list pinned in phase plan). DoD: sound unchanged (laws untouched yet), state round-trip v1+v2 (Focus 5), RT churn test (Focus 3), protected tests green, validators green. Likely 2 prompts.

**P2b — Content registry.** Files: `src/engine/content.rs`, loaders. Interfaces: `ContentRegistry::new(root: PathBuf)`, `resolve_wt(&str) -> Result<Arc<WtTable>, ContentError>`, `resolve_sample`, `resolve_sfz`, `resolve_ir`; `WtTable { frames: Vec<[f32;2048]>, name }`; lazy off-RT load, bounded cache, eviction off-RT. WAV `clm ` chunk + PCM16/24/float32; FLAC via claxon; SFZ line-parser (spaces in paths, `../` relative to category dir); missing → `ContentError::Missing` (Focus 2). Synthetic fixtures committed; real-content test env-gated (`TIDE_SERUM_ROOT`). **Carried from P2a review #5: add off-RT grace-period reclamation to `PatchSlot` retention before content refs enlarge snapshots (retention is currently unbounded under automated preset cycling).** DoD: unit tests green both targets.

**P3 — Wavetable parity.** Full frame depth; Serum WT-pos law + bandlimited mipmaps (rustfft, off-RT build; reuse then delete dead `warp.rs` grid); full warp set + warp2 + Remap graphs (inventory); unison 16/random-phase/stack/range; retire `inc*5` sine guard; A/B host unison cap 8→16. Introduces `checks/cpu_gate.c` (Focus 4). Re-baseline affected gate fixtures (documented). GUI: osc panel updates. DoD: law tests + cpu_gate + listening milestone 1. Likely 2 prompts.

**P4 — Converter + browser.** `src/patch/convert.rs`: IR→PatchV2 with per-preset `CoverageNote` list (dropped/approximated features); batch-convert 626 → `assets/factory/serum2/bank.json` + PROVENANCE; browser: folder categories, tags, search, coverage badges; Serum Init = sole init; legacy 13 removed; `factory_has_13_real_presets` etc. updated; native-preset-menu recalibrated; held-note switch test (Focus 5); corpus coverage report. DoD: all 626 load/play best-effort, gates green, installer 12/12, release-candidate refresh, listening milestone 2.

**P5 — Modulation.** `modcore.rs` (64 slots; sources: envs1–4/note/vel/relvel/AT/polyAT/rand/alt per-voice, LFOs1–10/macros1–8/wheel/bend/fixed global; dest registry physical units + per-dest smoothing; bipolar + aux/via), `envs.rs` (4, curve laws from inventory), `lfos.rs` (10, tension curves, sync `100·n⁴` ladder, Free/Trig/Env). v1 routes/macros migrate into core; `modmatrix.rs` + hardwired macros deleted. GUI: env/LFO editors, 64-row matrix page, 8 macro knobs. DoD: law tests (sync ladder, curve polarity, keytrack), gates green, listening milestone 3. Likely 2 prompts.

**P6 — Filters/routing.** 2 voice filters; type families per inventory (MG ladders 6/12/18/24 + EMS/Acid/Dirty variants, SVF L/H/B, dual-SVF Multi, Flanges morph, Comb/Flg/Phs +LP/HP/HL feedback, Diffuser, RM, Wsp, Reverb1, Exp); drive/fat/mix/level/pan; per-osc routing (Filter1/2/both/direct/master) + 2 FX busses + main/direct. GUI filter/routing page. DoD: response-curve law tests per type, gates, milestone 4.

**P7 — FX I.** `fx/mod.rs` framework (ordered racks, enable/dry-wet, ramps/tails, `ProcessStatus::Tail`); EQ, Comp, Distortion (modes incl. kAsym/kDiode1/kSineShaper), Utils, FXFilter. Legacy chorus/delay/reverb migrate into framework unchanged until P8/P9. GUI rack editor. DoD: framework + 5 effects law-tested, gates, milestone 5. Likely 2 prompts.

**P8 — FX II.** Delay (sync bounds/ping-pong/filter), Chorus, Flanger, Phaser, HyperD, Bode. DoD: sync-law tests (community-measured bounds), gates, milestone 6.

**P9 — FX III.** Reverb types per manual (PLATE/HALL/VINTAGE/NITROUS/BASIN) + corpus strings kHall/kVintage/kAbyss/kSpace (mapping probe P-9; RT60 laws independently measured per P-1), Conv (partitioned FFT convolution, rustfft, IR registry), Split/Split3/SplitMS. cpu_gate extended (Focus 4). DoD: RT60 law tests, conv impulse-response test, gates, milestone 7.

**P10 — Sub/noise + voicing.** SubOsc shapes (kRoundRect etc.), NoiseOsc (types/color/one-shot/pitch-track); mono/legato/porta (curve/always/scaled), poly≤32, global 2x/4x oversampling + CLAP latency compensation, master tuning 430–450 law. cpu_gate worst case. GUI voicing page + sub/noise panels. DoD: gates + milestone 8.

**P11 — Sampler/multisample.** FLAC one-shot/loop/start/end/trim/gain; SFZ key/vel zones, pitch_keycenter, amp_veltrack, embedded_sfz + external; sample-osc warp/unison/pan/level. GUI sampler panel. DoD: zone-selection tests, loop-click tests, gates, milestone 9 (pianos/808s).

**P12 — Granular.** Per manual 85–103: grain engine (density/length/window/scan/X-Y/randomization), warp, unison. GUI panel. DoD: law/determinism tests, gates, milestone 10.

**P13 — Spectral.** Per manual 104–122: FFT resynthesis engine (scan/cut/filter/mix/high-low freq), warp, unison. GUI panel. DoD: spectral-law tests, gates, milestone 11.

**P14 — Finish.** Arp parity (swing/latch/divisions per manual 244–266; clips stay flagged), coverage-report finalization, full harness recalibration pass, all validators/installer, final QA report, release-candidate refresh + SHA256SUMS + SOURCE_REVISION, listening milestone 12 (corpus sweep).

## Multi-prompt execution guidance

- **Prompt template (copy-paste per phase):**
  > Execute Phase **N** of `docs/superpowers/plans/2026-12-08-serum2-parity.md` in `/home/zephyradmin/Desktop/Tide`. First re-verify the baseline gates listed in Global Constraints. Expand the phase charter into a bite-sized plan at `docs/superpowers/plans/<date>-serum2-pN.md` (writing-plans skill), commit it, then implement task-by-task (TDD: failing test → implement → green → commit). Update `docs/release-qa-report.md` and the coverage report. Stop at the phase Definition-of-Done; if context runs short, commit green and report the exact resume point.
- One phase per prompt; P2a/P2b/P3/P5/P7 may each need two — split only at task boundaries, never mid-task, always commit green first.
- Listening is advisory/async: run `docs/serum2-listening-protocol.md` when available, log results in the QA report; failures become tracked coverage issues, not commit blockers.

---

## P0 — Foundations

### Task 1: Commit design + program plan

**Files:**
- Create: `docs/superpowers/specs/2026-12-08-serum2-parity-design.md`
- Create: `docs/superpowers/plans/2026-12-08-serum2-parity.md`

- [ ] **Step 1:** Write both files from the approved design/plan content.
- [ ] **Step 2:** Verify: `test -f` both; plan contains `## Global Constraints` and `### Task 9`.
- [ ] **Step 3:** Commit: `git add docs/superpowers && git commit -m "docs: Serum 2 parity design + program plan"`

### Task 2: Parity inventory from manual + corpus

**Files:**
- Create: `docs/serum2-parity-inventory.md`

- [ ] **Step 1:** Extract manual sections via `pdftotext -f X -l Y "/home/zephyradmin/Documents/Serum 2 User Guide.pdf" -`: WT osc 37–57, sub 123–127, noise 128–132, filters 133–143, mixer 144–151, FX 152–182, envs 183–187, LFOs 188–200, velocity/note 201–205, macros 206–208, matrix 209–214, voicing 215–218, arp 244–266, keyboard 267–273, multisample 58–67, sampler 68–84, granular 85–103, spectral 104–122.
- [ ] **Step 2:** Produce tables: every warp mode (+Var semantics), filter type (+Var), FX type/params/modes, env stages + curve-param law, LFO modes/sync ladder, mod source/dest ID maps (merge community tables + corpus histograms), voicing/tuning laws. Exact names as printed in the manual; page refs per section.
- [ ] **Step 3:** Verify: every FX/filter/type string observed in the corpus (inline scan: FXEQ FXComp FXReverb FXDelay FXDistortion FXFilter FXConv FXUtils FXChorus FXHyperD FXBode FXPhaser FXFlanger FXSplit FXSplit3 FXSplitMS; filter types MgL24 LadderEMS LadderMg MgL18 H18 H12 MgL6 H24 Diffuser LH12 DirtyMg LadderAcid HP12 L18 L12 L24 RM CombP B12 B24 Wsp Reverb1 Phase24P Exp; osc types kOsc_Wavetable kOsc_Sample kOsc_MultiSample kOsc_Granular kOsc_Spectral) appears in the inventory; unknowns listed explicitly with probe plan.
- [ ] **Step 4:** Commit: `docs: Serum 2 parity inventory (manual + corpus)`

### Task 3: License check + vendor data tables

**Files:**
- Create: `src/serum/vendor/NOTICE.md`
- Create: `src/serum/defaults.json`

- [ ] **Step 1:** Fetch LICENSE + parameter/default tables from `wiillownet/serum2-preset-loader` and `btesser/serum2vital` (raw GitHub). Confirm MIT (or compatible); record in NOTICE.md with attribution + source file list. If incompatible, fall back to manual-derived + probe-derived tables (note in QA report).
- [ ] **Step 2:** Port to `defaults.json`, schema:
```json
{
  "provenance": {"sources": [{"repo": "...", "license": "...", "files": ["..."]}]},
  "module_defaults": {"Env": {"kParamAttack": 0.0}, "LFO": {}, "Oscillator": {}, "WTOsc": {},
    "SampleOsc": {}, "MultiSampleOsc": {}, "GranularOsc": {}, "SpectralOsc": {},
    "NoiseOsc": {}, "SubOsc": {}, "VoiceFilter": {}, "Global": {}, "Arp": {}, "Macro": {},
    "FXEQ": {}, "FXComp": {}, "FXReverb": {}, "FXDelay": {}, "FXDistortion": {}, "FXFilter": {},
    "FXConv": {}, "FXUtils": {}, "FXChorus": {}, "FXHyperD": {}, "FXBode": {}, "FXPhaser": {},
    "FXFlanger": {}, "FXSplit": {}, "FXSplit3": {}, "FXSplitMS": {}, "ModSlot": {}, "RoutingSlot": {}},
  "source_ids": {"1": "ModWheel", "2": "Env1", "6": "LFO1", "16": "Velocity", "25": "Macro1"},
  "laws": {"lfo_sync": {}, "reverb_rt60": {}, "delay_sync_bounds": [], "fx_rate_runs": [], "indexed_params": {}},
  "probe_needed": []
}
```
(Module defaults keyed by module TYPE, shared across instances. Values from the repos; every corpus module covered or listed in `probe_needed`.)
- [ ] **Step 3:** Verify: `python3 -c "import json; d=json.load(open('src/serum/defaults.json')); ..."` — valid JSON, all corpus module types present in `module_defaults` or `probe_needed`, NOTICE.md names both repos + licenses.
- [ ] **Step 4:** Commit: `feat(serum): vendored MIT defaults/laws tables + NOTICE`

### Task 4: Corpus scanner + baseline coverage + listening protocol

**Files:**
- Create: `tools/serum/corpus_scan.py`
- Create: `docs/serum2-coverage-baseline.md`
- Create: `docs/serum2-listening-protocol.md`

- [ ] **Step 1:** Write `tools/serum/corpus_scan.py`: decode all presets (XferJson + zstd CLI + minimal CBOR decoder); stats (versions, tags, osc engines, filter types, FX histogram, mod sources/dests, slot counts, env/LFO usage, mono/poly, routing, arp); content resolution with proper SFZ line-parsing (`sample=` values run to end-of-line/next opcode, spaces allowed) and leading-slash/backslash normalization; SFZ refs resolve relative to `Multisamples/Factory/<Category>/`; `--root` arg (default `~/Documents/Xfer/Serum 2 Presets`), `--json` output option.
- [ ] **Step 2:** Run: `python3 tools/serum/corpus_scan.py --check` → Expected: CHECK-OK (626 decoded / 0 failures; WT 191 unique (217 raw) 100%; samples 100/100; SFZ 2709 normalized uniques 100%; IR 75/75 via case-insensitive fallback `maze.flac`→`Maze.flac`). Regression tests: `python3 tools/serum/test_corpus_scan.py` (14 tests). Inventory cross-check: `--cross-check docs/serum2-parity-inventory.md` → CROSSCHECK-OK.
- [ ] **Step 3:** Write `docs/serum2-coverage-baseline.md` (feature histograms + per-preset engine classification + content resolution results) and `docs/serum2-listening-protocol.md`: 12 reference presets (808 bass, WT morph pad, multisample piano, mono lead, granular, spectral, arp, FX-heavy, sub-heavy, dist-heavy, chorus-wide, conv-reverb — exact filenames picked from scan) + standard MIDI (A4 hold 2s; C4/E4/G4 chord 2s; 1/8-note run at 120 BPM; velocity 64/100/127 passes) + how to A/B under Wine + log format.
- [ ] **Step 4:** Commit: `tools: Serum corpus scanner + coverage baseline + listening protocol`

---

## P1 — Parser

**Interfaces produced (later phases consume these exact names):**
```rust
pub enum SerumError { Magic, Json, Size, Encoding, Zstd, Cbor, TooLarge }
pub struct PresetMeta { pub name: String, pub author: String, pub tags: Vec<String>,
                        pub product_version: String, pub raw: serde_json::Value }
pub enum PVal { Int(i64), Float(f64), Text(String), Bool(bool), Bytes(Vec<u8>),
                List(Vec<PVal>), Map(BTreeMap<String, PVal>) }
pub struct Module { pub plain: BTreeMap<String, PVal>, pub extra: BTreeMap<String, PVal> }
pub struct SerumPreset { pub meta: PresetMeta, pub modules: BTreeMap<String, Module> }
pub fn parse(bytes: &[u8]) -> Result<SerumPreset, SerumError>;
impl Module { pub fn f32(&self, key: &str, default: f32) -> f32;
              pub fn text(&self, key: &str) -> Option<&str>;
              pub fn list(&self, key: &str) -> Option<&[PVal]>; }
pub fn normalize_rel_path(s: &str) -> String;      // strips leading '/', '\', collapses '//', keeps '../'
pub fn sfz_sample_refs(sfz: &str) -> Vec<String>;  // line-based, spaces preserved
```

### Task 5: Deps + container reader

**Files:**
- Modify: `Cargo.toml` (add `ciborium`, `ruzstd`)
- Create: `src/serum/mod.rs`, `src/serum/fixtures.rs`
- Modify: `src/lib.rs` (wire `mod serum;`)

- [ ] **Step 1:** Add deps (pin versions; one-time non-`--locked` resolve, then `--locked` everywhere).
- [ ] **Step 2:** Write failing test `parse_minimal_synthetic_preset`: fixture bytes in `fixtures.rs` (XferJson + `{"fileType":"SerumPreset","presetName":"T"}` + zstd(CBOR `{"Env0":{"plainParams":{"kParamAttack":0.5}}}`), compressed once via `zstd` CLI during development, embedded as const); assert `meta.name=="T"`, `modules["Env0"].f32("kParamAttack",0.0)==0.5`.
- [ ] **Step 3:** Run → FAIL (module missing).
- [ ] **Step 4:** Implement container reader (magic, u64 json len, JSON meta, u32 size/enc, ruzstd decode) + `parse` skeleton + minimal IR.
- [ ] **Step 5:** Run → PASS; `cargo test --locked --release --features standalone --lib` green; `cargo build --locked --release --lib --target x86_64-pc-windows-gnu` compiles.
- [ ] **Step 6:** Commit: `feat(serum): XferJson container reader + synthetic fixture`

### Task 6: CBOR → IR

**Files:**
- Create: `src/serum/ir.rs`
- Modify: `src/serum/mod.rs`

- [ ] **Step 1:** Failing tests: `ir_value_kinds` (f16/f32/f64/int/bool/text/bytes/list/map round-trip), `default_sentinel_yields_empty_plain` (`"plainParams":"default"` → empty `plain`, extras preserved), `fx_rack_list_preserved` (FXRack0 `extra["FX"]` list order + inner maps), `curve_data_arrays` (LFO xVals/yVals/curveVals).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement ciborium::Value → PVal conversion; `plain`/`extra` split.
- [ ] **Step 4:** Run → PASS + full suite green.
- [ ] **Step 5:** Commit: `feat(serum): CBOR module IR`

### Task 7: Robustness guards (Review Focus 1)

**Files:**
- Modify: `src/serum/mod.rs`

- [ ] **Step 1:** Failing tests: `rejects_bad_magic`, `rejects_truncated_json`, `rejects_lying_uncompressed_size`, `rejects_unknown_encoding`, `rejects_truncated_zstd`, `rejects_oversized_json` (>16 MiB declared), `rejects_oversized_cbor` (>64 MiB declared), `rejects_truncated_cbor` — each asserts the specific `SerumError`, no panic.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement caps + declared-size verification before allocation.
- [ ] **Step 4:** Run → PASS + full suite green.
- [ ] **Step 5:** Commit: `feat(serum): parser size/encoding guards`

### Task 8: Path + SFZ helpers (Review Focus 2)

**Files:**
- Create: `src/serum/paths.rs`

- [ ] **Step 1:** Failing tests: `normalize_leading_slashes` (`//Analog/x.wav`→`Analog/x.wav`), `normalize_backslashes`, `sfz_refs_with_spaces` (`sample=Baby Grand Samples/XF 04 A-1.flac` → full path), `sfz_refs_relative_parent` (`../../../../Samples/Factory/...` preserved), `sfz_ignores_other_opcodes`.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run → PASS + full suite green.
- [ ] **Step 5:** Commit: `feat(serum): path normalization + SFZ ref extraction`

### Task 9: Full-corpus smoke + defaults API

**Files:**
- Modify: `src/serum/mod.rs`
- Create: `tools/serum/parse_all.sh`

- [ ] **Step 1:** Add `#[ignore]` test `parse_entire_local_corpus` (walks `$TIDE_SERUM_ROOT/Presets/Factory`, asserts 626/626 parse, version histogram ⊆ {2.0.11…2.0.15}).
- [ ] **Step 2:** Add `Module::f32/text/list` defaults-expansion accessors backed by `defaults.json` (include_str!); failing test `absent_key_uses_vendored_default`. Accessor contract (see NOTICE.md): a defaults entry is either a scalar (use directly) or a rich object — use `default_stored` (Env entries carry per-instance maps keyed Env1..Env4; select by module instance name, Env0→Env1); missing entry → caller-supplied default. Canonical osc-type token `kOsc_WT` (alias `kOsc_Wavetable`); absent kParamType MUST map to WT.
- [ ] **Step 3:** Run → FAIL → implement → PASS.
- [ ] **Step 4:** Run: `TIDE_SERUM_ROOT="$HOME/Documents/Xfer/Serum 2 Presets" cargo test --locked --release --features standalone --lib -- --ignored parse_entire_local_corpus` → 626/626.
- [ ] **Step 5:** Full baseline gates green (parser not yet engine-wired). Commit: `feat(serum): corpus smoke test + defaults accessors`

**P1 DoD:** all 626 parse; malformed inputs safe; both targets build; baseline green.
