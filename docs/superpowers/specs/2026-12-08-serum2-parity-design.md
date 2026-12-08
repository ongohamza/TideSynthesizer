# Design: Serum 2 Factory-Preset Parity for Tide

Status: APPROVED (2026-12-08). Plan: `docs/superpowers/plans/2026-12-08-serum2-parity.md`.

## Intent

Replace Tide's 13 default presets with all 626 Serum 2 factory presets. Tide natively
parses `.SerumPreset` (embedded converted bank + runtime import). Playback target ≈95%
of Serum 2.1.5, with full editing UI for every new component, built on one clean
architecture with no redundant systems.

Why: the user wants Serum's factory sound library inside their own synth, faithfully,
and is willing to run a multi-prompt program to get there.

## Facts established during design (read-only recon, 2026-12-08)

- 626 factory `.SerumPreset` files at `~/Documents/Xfer/Serum 2 Presets/Presets/Factory/`
  (30 category folders; `purchased-serum-presets/` holds Serum 1 `.fxp`, out of scope).
  All 626 decoded in memory, 0 failures. Product versions 2.0.11–2.0.15.
- Content all on disk under `~/Documents/Xfer/Serum 2 Presets/`: `Tables/` 289 WAVs
  (167 MB; 217 unique referenced), `Samples/` 856 files (197 MB; 100 referenced, FLAC),
  `Multisamples/` 904 MB (FLAC + SFZ, embedded SFZ text inside presets), `Impulses/`
  53 MB (75 IRs referenced). Leading-slash path variants normalize; SFZ `sample=` refs
  resolve relative to `Multisamples/Factory/<Category>/`.
- Format: `XferJson\0` + u64le JSON len + JSON metadata + u32le uncompressed size +
  u32le encoding (2 = zstd) + zstd frame of CBOR. CBOR = flat module map
  (`Oscillator0..4`, `Env0..3`, `LFO0..9`, `VoiceFilter0/1`, `Macro0..7`, `ModSlot0..63`,
  `FXRack0..2`, `Global0`, `RoutingSlot0..6`, `Arp0`, …). `plainParams` holds only
  non-default values in real units; `"default"` sentinel / absent key = Serum default.
  Oscillator3 = noise, Oscillator4 = sub; Oscillator0..2 select engine via
  `kParamType` (`kOsc_Wavetable` default, `kOsc_Sample`, `kOsc_MultiSample`,
  `kOsc_Granular`, `kOsc_Spectral`). Mod slots carry `source:[id,aux]`,
  `destModuleTypeString/ID/ParamName/ParamID`, `kParamAmount` (percent), `kParamBipolar`.
- Corpus usage (measured): mod slots median ~19 active (max 53); macros 1–8 are the
  dominant sources; 625/626 presets edit all 4 envs; 560+ use ≥1 LFO (145 edit all 10);
  208 mono presets; poly up to 32; filter types ~25 distinct strings; FX instances:
  EQ 687, Comp 540, Reverb 505, Delay 448, Dist 435, Filter 365, Conv 236, Utils 209,
  Chorus 196, HyperD 179, Bode 130, Phaser 109, Flanger 52, Split×3 77. Osc slots:
  WT 1403, MultiSample 246, Sample 110, Granular 66, Spectral 53.
- Serum 2.1.5 installed + licensed under Wine (`~/.wine/drive_c/Program Files/Common
  Files/VST3/Serum2.vst3`, prefs + user preset evidence Nov 13). Manual:
  `~/Documents/Serum 2 User Guide.pdf` (v2.0.18, manual 1.0.3).
- No Rust Serum-preset crate exists. Community references (format + measured laws):
  `wiillownet/serum2-preset-loader` (MIT), `btesser/serum2vital` (docs/FORMATS.md),
  `KennethWussmann/serum-preset-packager`, `cboone/serum-2`. Rust precedent:
  `Akurganow/sound-to-serum` (ciborium read + zstd).

## Goals

- G1: Read-only Rust `.SerumPreset` parser (v2.0.11–2.1.5 files), embedded + runtime import.
- G2: All 626 factory presets in the browser (folder categories, tags, search, per-preset
  coverage badges); Serum's Init becomes the sole init preset.
- G3: Engine parity for corpus-used features: 64-slot matrix / 8 assignable macros;
  4 curved envs; 10 LFOs (tension curves, sync ladder, Free/Trig/Env); 2 filters
  (~25 used types) + per-osc routing/busses; 16 FX types in 3 ordered racks (incl.
  convolution IRs); runtime wavetables (full frame depth, Serum pos law, bandlimited
  morph, full warp set + warp2 + remap graphs, unison ≤16 incl. random phase);
  sub/noise/sampler/multisample/granular/spectral engines; mono/legato/portamento;
  poly ≤32; 2x/4x oversampling; master tuning.
- G4: Functional editing UI for each new module, delivered with its engine phase.
- G5: Per-preset + corpus coverage reports; unsupported/approximated features noted,
  never silent.
- G6: All existing gates green at every commit; RT-safety and protected-mode tests
  never regress. Re-baselining of gate fixtures is allowed where a phase intentionally
  changes laws (documented in QA report, listening sign-off at milestones).
- G7: Commit per completed task; QA-report stage per phase; release-candidate refresh
  at P4 and P14 (and checksums whenever shipped artifacts rebuild).

## Non-goals

Serum 1 `.fxp` parsing (optional later program); clip player / MIDI clips, MPE,
microtuning/scalars, wavetable drawing editor, skins, preset-preview audio, drag-to-DAW
(flagged in coverage when a preset uses them); automated Serum reference-render A/B gate
(user chose unit tests + listening; optional appendix later); public redistribution of
Xfer content.

## Anti-goals

Two competing modulation/param systems; a big-bang rewrite leaving gates red across
phases; embedding Xfer audio (1.2 GB); heap work in the RT path; breaking existing
146 host param IDs/automation.

## Constraints

- Repo toolchain env exports + `--locked`; native release builds for GUI harnesses;
  Windows cross `x86_64-pc-windows-gnu`; new deps pure Rust only.
- RT: zero heap ops in `process_sample`; content loads / Arc swaps off-RT.
- Xfer audio content read at runtime from the Serum root (default
  `~/Documents/Xfer/Serum 2 Presets`, configurable in Settings); missing → badge +
  procedural fallback. Converted preset JSON + synthetic fixtures committed for
  personal use with PROVENANCE note; public redistribution needs Xfer permission.
- Protected worker keeps its verified in-process+L path; patch-over-IPC deferred (P04).
- Pixel harnesses recalibrated whenever layout changes.
- CPU: graceful budget scaling (degradation priority: unison density → oversampling →
  voice count); global 2x/4x oversampling with latency compensation; profiling gate
  asserts dropout-free rendering at 44.1 kHz / 256-frame buffers under that policy.

## Approach (chosen: A — patch-driven core)

One early refactor makes the engine consume an immutable extended patch
(`Arc<RenderPatch>` swapped off-RT via `arc_swap`), then parity phases. Rejected:
B flat-param extension (600+ params, duplicate mod paths); mapping-only (fails 95%);
external Python converter (user wants native parsing).

Parser: in-repo read-only `src/serum/` using `ciborium` (CBOR) + `ruzstd` (pure-Rust
zstd decode) + existing `serde_json`; FLAC via `claxon`; no write support. Reuse
MIT-licensed community parameter/default tables and measured laws with attribution
(license verification in P0).

## Architecture (single system)

1. `src/serum/` — container → typed IR (real units) → defaults expansion, path
   normalization, SFZ ref extraction, embedded-data handling.
2. Content registry (`src/engine/content.rs`) — runtime, name-keyed, lazy off-RT load,
   Arc cache, bounded eviction off-RT: WAV (`clm ` frame chunk), FLAC, SFZ (embedded +
   file), IRs. Legacy 16 banks map in; u8 bank indices retired for new patches.
3. Patch v2 (`src/patch.rs`) — module-based serde JSON (envs/LFOs/matrix/macros/
   filters+routing/FX racks/osc-engine descriptors/voicing/content refs); v1 migration
   kept; validation extended.
4. RenderPatch (`src/engine/render_patch.rs`) — immutable Arc swapped off-RT; existing
   146 host params remain a stable façade feeding it through the current lock-free
   queue; ~80 appended performance params (macros 1–8, filter 2, FX enables/wets,
   voicing, sub/noise levels). ONE modulation core (`src/engine/modcore.rs`): 64 slots,
   source registry (per-voice envs/note/vel/relvel/AT/polyAT/rand/alt; global
   LFOs/macros/wheel/bend/fixed), dest registry in physical units with per-dest
   smoothing, bipolar + aux/via. Replaces modmatrix.rs + hardwired macros at P5.
5. Engines — WT (full frames, Serum pos law, rustfft mipmaps off-RT, full warp set +
   warp2 + remap graphs, unison parity), sub, noise, sampler (FLAC + SFZ zones),
   granular, spectral; 2 filters + routing/mixer/busses; 4 curved envs; 10 LFOs;
   FX framework (3 ordered racks, 16 types with modes); voicing (mono/legato/porta,
   poly ≤32, oversampling, tuning).
6. GUI — Serum-style browser + 8 macro knobs + per-module editors shipped with each
   engine phase in Tide's existing design language.

## Verification

TDD against manual-derived + community-measured DSP laws; all existing gates green
each phase; corpus coverage report; user listening milestones each phase (advisory,
async; fixed ~12-preset reference set + standard MIDI riff; logged in QA report).
"95%" is a design target validated by law-tests + listening, not an automated score.

## Decisions locked with the user

1. Approach A (patch-driven core).
2. Granular + spectral engines INCLUDED in the program (P12/P13).
3. No automated Serum A/B render gate — tests + ears.
4. Full editing UI for all new modules (not playback-only).
5. Re-baseline to Serum: default state becomes Serum Init; legacy seed/tuned sound
   retired; gate fixtures re-baselined to new laws; v1 patches/host sessions migrate
   best-effort, documented. No legacy-compat render path.
6. Performance-subset DAW automation (~60–100 appended stable host params); deep
   module params GUI/patch-only, persisted via state fields.
7. CPU contract: scalar core kept; graceful budget scaling; global 2x/4x oversampling
   with latency compensation; dropout-free profiling gate at 44.1 kHz/256.
8. Listening milestones advisory (automated gates block commits; listening async).

## Left to the builder

Exact defaults/curve laws (port MIT tables, probe installed Serum if needed), per-type
filter circuits, warp math specifics, SFZ opcode subset, granular/spectral algorithm
details, GUI layout specifics within the existing design language.
