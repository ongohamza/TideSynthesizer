# Serum 2 Factory Corpus — Coverage Baseline (P0)

Generated 2026-12-08 by `python3 tools/serum/corpus_scan.py --check`
(root `~/Documents/Xfer/Serum 2 Presets`). Full per-preset records:
`python3 tools/serum/corpus_scan.py --json <out>`. This is the pre-implementation
baseline; phases update coverage via `tools/serum/coverage_report.py` (P4).

## Corpus

- **626 presets decoded, 0 failures.** Versions: 2.0.11×411, 2.0.12×169, 2.0.13×39,
  2.0.14×4, 2.0.15×3 (installed Serum: 2.1.5, backward compatible).
- Categories: Bass 114, Pad 73, Lead 54, Pluck 47, Synth 45, SFX 36, Seq 21,
  Keyboard 20, Drum 19, Arp 18, Guitar 17, Loop 17, Organ 16, E Piano 15,
  Soundscape 13, String 13, Brass 12, Piano 12, Vox 11, Chord 9, Drumkit 8,
  Orchestral 8, Mallet 7, Bell 5, Template 4, Woodwind 4, Hit 3, Instrument 3,
  Hoover 2. (`purchased-serum-presets/` = Serum 1 `.fxp`, out of scope.)

## Oscillator engines (per preset; sets overlap)

| Engine | Presets | Slots (of 1878) |
|---|---|---|
| Wavetable | 543 | 1403 |
| Sub | 470 | — |
| Noise | 330 | — |
| Multisample | 157 | 246 |
| Sample | 74 | 110 |
| Granular | 67 | 66 |
| Spectral | 57 | 53 |

WT-only (± sub/noise): **358 presets**. Top combos: (Sub,WT) 143, (Noise,Sub,WT) 142,
(Noise,WT) 42, (MultiSample,Sub,WT) 40, (WT) 25.
Sub shapes observed: kTriangle 33, kRoundRect 29, kSaw 21, kSquare 21, kPulse 10
(kSine = default, never written). Noise types: White 62, Geiger 16, Pink 12, Brown 3.

## Modulation

- Active mod slots: **median 20**, mode 18, max 53; only 1 preset has 0.
- Sources (id:uses): macros 25–32 dominate (862–971 each); 1 ModWheel 868;
  6 LFO1 895, 7 LFO2 628, 8 LFO3 463, 9 LFO4 299, 10 LFO5 159, 11 LFO6 85,
  12 LFO7 69, 13 LFO8? 34, 14 LFO9? 33, 15 LFO10? 18; 16 Velocity 614;
  3 Env2 558, 4 Env3 230, 2 Env1 124, 5 Env4 70; 17 Note 272; 18 AT 152;
  21 NoteOnRand1 146; 59 RandDiscrete 48; 23 Alt 57; 38 Fixed 23;
  **39:34, 40:32, 41:14, 42:19, 43:2, 44:2, 47:2, 48:2 — UNKNOWN ids (probe P-4)**;
  34/35/36 MPE 6/3/1; 49–52 audio taps 15/3/2/9; 58 VoiceIndex 1; 20 NoiseOsc 4.
- Top dests: Osc Volume 1842, VoiceFilter Freq 1516, Osc Fine 562, WTOsc Warp 562,
  WT TablePos 526, FXReverb Wet 388, Env Decay 357, FXFilter Freq 348, Delay Wet 329,
  Env Attack 311, LFO Rate 294, Macro Value 233, Osc Pan 233, Filter Reso 232,
  WTOsc Warp2 225, Dist Wet 222, Osc CoarsePit 209, Env Sustain 184, EQ Gain2 173,
  Osc Detune 168, LFOPointModBus 160, Filter LevelOut 153 / Wet 152 / Drive 147.
- Envelopes: 625/626 edit all 4. LFOs edited: 10×145, 2×111, 1×78, 4×71, 3×70,
  0×66, 5×56, 6×18, 8×7, 7×3, 9×1. Modes: Free 1426, (default) 1038, Envelope 254.
  **Types: Rossler 204, Lorenz 187, RandomSH 77, Path 34** (chaos = LFO type).

## Filters

579 slots at default type. Explicit: MgL24 41, LadderEMS 40, LadderMg 36, MgL18 35,
H18 33, H12 31, MgL6 30, H24 23, Diffuser 22, DirtyMg 21, LH12 21, LadderAcid 20,
HP12 19, L12 16, L18 16, L24 15, RM 15, CombP 14, B12 13, B24 12, Wsp 12, Reverb1 10,
Phase24P 9, BandReject 8, Exp 8, ExpBPF 8, LNH24 8, BPN12 7, H6 7 (+ tail).
`Exp` AND `ExpBPF` both occur → Exp ≈ Exp MM (probe P-3). Mapping table:
`docs/serum2-parity-inventory.md`.

## FX (instances across 3 racks; type ids fixed)

FXEQ=7 ×687, FXComp=5 ×540, FXReverb=6 ×505, FXDelay=4 ×448, FXDistortion=0 ×435,
FXFilter=8 ×365, FXConv=11 ×236, FXUtils=12 ×209, FXChorus=3 ×196, FXHyperD=9 ×179,
FXBode=10 ×130, FXPhaser=2 ×109, FXFlanger=1 ×52, FXSplit=13 ×43, FXSplit3=14 ×19,
FXSplitMS=15 ×15.

- Distortion modes (17 observed; manual names only 4 → corpus is authoritative for
  P7): kOverdrive 52, kDownsample 48, kTapeSat 41, kDiode1 38, kSoftClip 30,
  kDiode2 29, kSoftSat 28, kAsym 21, kSineShaper 14, kHardClip 11, kStompBox 8,
  kZeroSquare 8, kSinFold 6, kXShaper 6, kRectify 5, kLinFold 4, kXShaperAsym 1.
  Absent mode = default (Tube).
- Reverb types: kHall 256, kVintage 87, kAbyss 41, kSpace 20; absent = PLATE
  (default). Manual types are PLATE/HALL/VINTAGE/NITROUS/BASIN, with Space a
  NITROUS sub-mode (p176–177) — kSpace is stored as a top-level type in 2.0.x
  (probable NITROUS-Space); kAbyss has no manual counterpart. Both UNRESOLVED,
  probe P-9 (see inventory appendix). NITROUS/BASIN never appear as type strings.

## Wavetable storage keys (probe P-6 partially answered)

Per-osc WT params: `kParamWarpMenu` ×661 / `kParamWarpMenu2` ×261 (**two warp slots,
mode stored as menu string**), `kParamWarp` ×346 / `kParamWarp2` ×114 (amounts),
`kParamWarpVar` ×20 / `kParamWarpVar2` ×5 (Var faders), `kParamTablePos` ×643,
`kParamRandomPhase` ×224, `kParamInitialPhase` ×125, `kParamPhaseMemory` ×30,
`kParamXfadeMode` ×28 (morph interpolation mode), `kParamUnisonWTPos` ×15.
Observed menu strings (top): kPD_OSC 97, kSync 85, kFM_OSC 54, kPD_SUB 51,
kDistTube 40, kFM_SUB 38, kBendPos 37, kPWM 26, kFM_NOISE 17, kBendPosNeg 15,
kPD_OSC2 15, kBendNeg 14, kDistSoftSat 14, kRM_OSC 13, kAM_OSC 12, kFM_OSC2 12,
kRM_SUB 9, kQuantize 7, kFilterLPF 16 (warp2). Full list: scanner JSON.

## Voicing / routing / arp

Mono 208 / poly 418. PolyCount: default 435, 16×41, 12×35, 10×17, 4×14, 1×11,
6×11, 2×9, 32×9, 14×7. Routing dests: default 2940, Filter 1219, None 118,
Direct 61, Master 44. Arp enabled: 33 presets.

## Content resolution (all green)

| Content | Unique refs | Resolved | Notes |
|---|---|---|---|
| Wavetables | 191 (217 raw) | 191/191 | leading `/`/`//` variants normalize |
| Samples | 100 | 100/100 | FLAC under `Samples/` |
| SFZ sample refs | 3192 | 3192/3192 | `sample=` runs to end-of-line or next opcode (spaces kept); `//` stripped only at a token boundary (a `//` inside a path is a duplicate slash, normalized — not a comment); refs relative to the SFZ's own dir at ANY depth under `Multisamples/`, incl. `../../../../Samples/...` crossovers |
| IRs | 75 | 75/75 | `Factory/Medium/maze.flac` → actual `Maze.flac`: **case-insensitive filename fallback required** |

## Findings that bind implementation

1. **P2b ContentRegistry:** case-insensitive filename fallback (Windows-authored
   library); SFZ base-dir resolution at arbitrary depth; `../` crossovers into
   `Samples/`; normalize leading/duplicate slashes and backslashes.
2. **P3 WT:** two warp slots per osc (menu string + amount + Var each);
   `kParamXfadeMode` morph interpolation; `kParamPhaseMemory`; random phase flag.
3. **P5 modulation:** source ids 39–44/47/48 must be probed before the matrix is
   final; ids 13–15 consistent with LFO8–10 (verify); chaos is an LFO TYPE
   (Rossler/Lorenz/RandomSH/Path), not a matrix source.
4. **P7 distortion:** implement the 17 corpus mode strings; default Tube.
5. **P9 reverb:** kAbyss/kSpace unmapped to the manual's 5 types (probe P-9);
   Plate is the absent-default; Nitrous/Basin storage form unknown.
6. **P6 filters:** probe CombP / Phase24P / Exp / Reverb1 / default type (P-3).
7. **Cross-check regression:** `corpus_scan.py --cross-check docs/serum2-parity-inventory.md`
   asserts every observed corpus string (193) appears in the inventory appendix.
