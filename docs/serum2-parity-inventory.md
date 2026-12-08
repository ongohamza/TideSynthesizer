# Serum 2 Parity Inventory — Tide

Status: P0 baseline (2026-12-08). Sources: Serum 2 User Guide v2.0.18 (manual 1.0.3,
`~/Documents/Serum 2 User Guide.pdf`), 626-preset factory corpus scan, MIT-licensed
`wiillownet/serum2-preset-loader` measurements (see `src/serum/vendor/NOTICE.md`).
`btesser/serum2vital` is GPL-3.0 → **excluded** (no code/table expression copied);
its observed facts are re-verified independently via the probe plan below.

This document is the single source of Serum feature names/semantics for phases
P3–P14. Phases cite it; they do not re-derive ad hoc. "UNCLEAR" items inside each
section are open questions; the consolidated probe plan here assigns them owners.

## Preset-string ↔ manual-name mappings (corpus cross-check)

### Oscillator engines (`OscillatorN.plainParams.kParamType`)
| Preset string | Manual engine | Section |
|---|---|---|
| kOsc_Wavetable (alias; canonical token kOsc_WT per MIT source) | Wavetable oscillator — factory corpus NEVER writes the type for WT; absent MUST map to WT | A |
| kOsc_Sample | Sample instrument (sampler) | F |
| kOsc_MultiSample | Multisample instrument (SFZ) | F |
| kOsc_Granular | Granular synthesis | F |
| kOsc_Spectral | Spectral synthesis | F |

Fixed roles (corpus-verified): `Oscillator3` = Noise (`NoiseOsc3`), `Oscillator4` = Sub
(`SubOsc4`). Sub shape `kRoundRect` = manual "Rounded Rect" (other shape keys probe P-7).
Noise types observed: `White` (manual: White/Pink/Brown/Geiger + factory samples).

### Filter types (`VoiceFilterN.plainParams.kParamType`)
| Preset string | Manual name | Confidence |
|---|---|---|
| MgL6 / MgL18 / MgL24 | MG Low 6/18/24 (FAT) | high |
| L12 / L18 / L24 | Low 12/18/24 SVF (FAT) | high |
| H12 / H18 / H24 | High 12/18/24 SVF (FAT) | high |
| B12 / B24 | Band 12/24 (Band/Peak/Notch family) | high |
| HP12 | Multi HP (dual SVF High+Peak), 12 dB | medium — probe P-3 |
| LH12 | Multi LH (dual SVF Low+High), 12 dB | medium — probe P-3 |
| LadderMg / LadderAcid / LadderEMS | MG Ladder / Acid Ladder / EMS Ladder (SMOOTH) | high |
| DirtyMg | MG Dirty (PAIN) | high |
| Diffuser | Diffusor (STAGES) — spelling differs | high |
| RM | Ring Mod (SPREAD) | high |
| Wsp | Wsp (MORPH) | high |
| Reverb1 | Misc "Reverb" (DAMP), variant 1 | medium — probe P-3 |
| CombP | UNRESOLVED (Comb 2? Dist.Comb 1? Combs?) | probe P-3 |
| Phase24P | UNRESOLVED (phaser-family, 24?) | probe P-3 |
| Exp | UNRESOLVED (Exp MM vs Exp BPF) | probe P-3 |
| (default when absent) | Init filter type — probe P-3 (wiillownet: MgL12-family default) | probe P-3 |

### FX keys (`FXRackN.FX[].<key>`, `type` id)
| Preset key | Manual name | Pages |
|---|---|---|
| FXEQ | Equalizer | 169–170 |
| FXComp | Compressor (SINGLE / MULTIBAND) | 162–164 |
| FXReverb | Reverb (PLATE/HALL/VINTAGE/NITROUS/BASIN) | 175–177 |
| FXDelay | Delay (NORMAL/PING-PONG/TAP-> DELAY) | 165–167 |
| FXDistortion | Distortion (13 types; 4 named in manual) | 167–169 |
| FXFilter | Filter (31-entry type table) | 170–172 |
| FXConv | Convolve (IR) | 164–165 |
| FXUtils | Utility | 182 |
| FXChorus | Chorus | 162 |
| FXHyperD | Hyper/Dimension | 173–174 |
| FXBode | Bode | 161 |
| FXPhaser | Phaser | 174–175 |
| FXFlanger | Flanger | 172–173 |
| FXSplit | Splitter L/H | 177–178 |
| FXSplit3 | Splitter L/M/H | 179–180 |
| FXSplitMS | Splitter M/S | 180–181 |

### Warp modes
Manual prints **62 warp entries** (section A): Off, Sync(+Var), Alt Warp family
(Bend±/PWM/Asym±/Flip/Mirror/Remap1–4/Quantize/Odd-Even), Filter (LPF/HPF),
Distortion family (14), FM family (9 incl. Thru-Zero/Exp/Linear), PD family (7),
AM family (6), RM family (6), Swap Warps. Tide today implements 13 with different
semantics — P3 maps per family. Preset storage keys for warp mode/amount: capture
during P1 corpus smoke (probe P-6).

## Consolidated probe plan (owners)

- **P-1 (P5/P8/P9):** GPL-only laws excluded from vendoring — `lfo_sync` ladder,
  `reverb_rt60` per-type laws, `delay_sync_bounds`, `fx_rate_runs`. Re-derive
  independently: manual ranges + measure against installed Serum 2.1.5 (save probe
  presets, read back display values under Wine). Record OUR measurements in
  `src/serum/defaults.json` laws with `verified: true`.
- **P-2 (P7):** Distortion: manual claims 13 types, names only Tube/Downsample/
  X-Shaper/X-Shaper(Asym). Enumerate the full menu from the plugin (Wine GUI);
  corpus anchors: `kAsym`, `kDiode1`, `kSineShaper` observed in `kParamMode`.
- **P-3 (P6):** Filter string ambiguities: CombP, Phase24P, Exp, Reverb1, default
  type, Multi slope suffixes (HP12/LH12), Diffuser/Diffusor spelling. Method: save
  single-filter probe presets in Serum 2.1.5, decode `kParamType` strings.
- **P-4 (P5):** Mod source ids 39–44 occur in corpus (~1 routing/10 presets) but the
  manual's 49-source menu accounts for ids 1–38 + 49–59 only. Probe: matrix preset
  cycling every source menu entry, decode ids. Also verify ids 13/14/15 = LFO8/9/10
  (manual menu order + corpus correlation support this; `defaults.json` marks the
  whole source_ids map `verified: false` until probed).
- **P-5 (P5):** Envelope curve law: presets store kParamCurve1/2/3 (50.0, 66.6…);
  manual states matrix CRV 50% = linear only. Derive curve math + verify by render
  comparison (listening) in P5. Env stages per manual: ATK/HOLD/DEC/SUS/REL (no
  DELAY printed; multisample pane shows DELAY — reconcile).
- **P-6 (P1/P3):** Warp storage keys + per-mode knob semantics (62 modes); capture
  WTOsc plainParams key histogram in P1 corpus smoke.
- **P-7 (P10/P11/P12/P13):** Sub shape keys + units; noise param units; voicing
  POLY min/max + PORTA range; arp full division/shape lists; granular/spectral
  numeric ranges (manual image-only menus); per-engine warp subsets.
- **P-8:** `Factory/Medium/maze.flac` IR referenced but not found at expected path —
  locate during P2b content resolution (Task 4 scan investigates).

## Corpus usage anchors (measured 2026-12-08, 626 presets)

Osc slots: WT 1403 / MultiSample 246 / Sample 110 / Granular 66 / Spectral 53.
FX instances: EQ 687, Comp 540, Reverb 505, Delay 448, Dist 435, Filter 365, Conv 236,
Utils 209, Chorus 196, HyperD 179, Bode 130, Phaser 109, Flanger 52, Split×3 77.
Mod slots: median ~19 active (max 53); dominant sources macros 1–8, LFO1, ModWheel;
dominant dests Osc Volume, VoiceFilter Freq, WTOsc Warp, Osc Fine, WT TablePos.
625/626 edit all 4 envs; 560+ use ≥1 LFO (145 edit all 10); 208 mono; poly ≤32.
Full histograms: `docs/serum2-coverage-baseline.md`.

---
# Serum 2 User Guide — Feature Inventory A: Wavetable / Sub / Noise Oscillators

Source: `/home/zephyradmin/Documents/Serum 2 User Guide.pdf` (printed page = physical page).
Extracted with `pdftotext` (plain + `-layout`) for pp. 37–57, 123–127, 128–132; page images of pp. 46 and 49 rendered to verify UI labels.
Names below are exactly as printed. Values not printed in the manual are NOT invented; gaps are flagged `UNCLEAR`.

---

## 1. Wavetable (WT) Oscillator — pp. 37–57

General: three multi-purpose oscillator modules (OSC A / OSC B / OSC C), each usable in wavetable mode; dedicated NOISE and SUB oscillators are separate (p. 39). Serum tables are multi-cycle; playback is band-limited to avoid Nyquist-reflection aliasing, SSE-optimized (p. 37).

Wavetable structure (p. 38): up to **256 subtables (frames)**, each frame = **2048 samples**, 32-bit; max file size 2048 × 256 × 32 bits = 2 MB. Missing frames interpolated at load time by **crossfading (mix blend)** or **spectral morphing (frequency + phase blend)**; interpolation type is embedded in the file, not the computed waveforms.

### 1.1 Phase — pp. 41–43
- `PHASE` control sets where the oscillator begins playback at note trigger (analogous to sample start) (p. 41).
- Units: panel screenshot shows degrees (`Φ 180°`, pp. 46/49); text example "Set PHASE to 0 degrees" (p. 43); text also references percent: "0% or 50% represent the zero crossings in a default sine wave" (p. 42).
- Audible when: smooth waveform + fast ENV 1 attack (click at non-zero-crossing start); multiple oscillators with RAND off (phase cancellation changes tone) (p. 42).
- In 2D view, moving PHASE shows a yellow line marking note onset (p. 42).
- UNCLEAR: full PHASE range is not printed (0–360° implied by degree display but never stated; % vs ° display relationship not stated).

### 1.2 Randomize phase (RAND) — pp. 42–43
- `RAND` alters the PHASE value by a random amount **for each new voice** (p. 42).
- Range: 0–100% (example steps: RAND 0 percent → 100%; panel shows `Φ RAND 100`) (pp. 42–43, 46).
- Uses: varied note onset click/thump; varied inter-oscillator phase cancellation; removes unison "laser zap" (at 100% the zap is gone) (pp. 42–43).
- Example context (p. 43): PHASE 0°, RAND 0%, UNISON 8, DETUNE ≈ 0.10 (10 o'clock) produces the zap; raising RAND introduces a random phase offset per voice.

### 1.3 Phase Legato — p. 43
- Default (Serum 1 behavior): Legato disabled (VOICING section) + voice stolen → WT phase does **not** reset at note on; Legato enabled + polyphonic playback → phase **does** reset at note on (zap audible).
- Right-click PHASE → **Phase Legato** toggles to the opposite behavior.

### 1.4 Phase Memory — p. 44
Drop-down menu; specifies how phase and phase randomization are determined for new notes:
| Option | Description (as printed) |
|---|---|
| **All Voices** | New notes use the PHASE and RAND control settings for all voices. Default setting. |
| **Contiguous** | New notes continue with the phase of the previous note. |
| **Per Voice** | New notes start with the same editable phase each time. |
- Per Voice note: if set while notes are sounding, Serum captures the current phase from the most-recently sounded note (p. 44).

### 1.5 Wavetable Position (WT POS) — p. 45 (structure p. 38)
- `WT POS` knob selects the currently audible frame (subtable). Minimum setting = **1** selects the first frame (yellow highlight) (p. 45).
- Units: frame index (1 … number of frames in the loaded table; tables hold up to 256 frames, p. 38). Current frame number shown lower-left of 3D waveform display (p. 39).
- Automating WT POS glides through frames (p. 38).
- Right-click WT POS → **Smooth Interpretation**: smoother, non-destructive waveform transitions while morphing between positions (p. 45).
- UNCLEAR: knob law (linear vs. exponential/log frame mapping) is not stated; maximum knob value vs. frame count relationship not stated beyond min = 1.

### 1.6 Unison — pp. 45–48
- `UNISON` field: number of stacked voices, **up to 16** (p. 45). Click-drag or double-click to type. "Classic magic number" = 7.
- Level compensation: Serum keeps perceived volume constant as voice count increases (p. 45).
- UNISON field color changes with voice count as a CPU-usage reminder (p. 45).
- Unison settings panel opened via gear button (p. 46). Screenshot (p. 46) shows fields: MODE (LINEAR), STACK (OFF), WIDTH (100), RANGE (2), WT POS (0), WARP A (0), WARP B (0).

**Unison MODE list (detune modes)** (pp. 46–47):
| Mode | Semantics (as printed) |
|---|---|
| **Linear** | Detuning between each additional voice increases consistently/linearly; voices spaced evenly in frequency; smooth, controlled, thick coherent texture. |
| **Super** | Voices slightly detuned with emphasis on dense, powerful sound, often slight stereo spread; lush wide supersaw character. |
| **Exp** | Detuning increases exponentially away from central pitch; spacing widens more quickly outward; dramatic, aggressive spread. |
| **Inv** | Inverted detuning: lower voices detuned more sharply than higher ones; phasing effects / unconventional profile. |
| **Random** | Random detune per voice instead of even spacing; organic/chaotic textures. |

**Unison STACK list (stack modes)** (p. 47):
| Mode | Semantics (as printed) |
|---|---|
| **Off** | Do not stack the unison voices. |
| **12 (1-3x)** | Distribute voices between original pitch and octave transpositions, range 1–3 octaves higher. |
| **12+7 (1-3x)** | Distribute voices between original pitch, fifth, and octave transpositions, range 1–3 octaves higher. |
| **Center-12** | Transpose the center voices down one octave. |
| **Center-24** | Transpose the center voices down two octaves. |

**Other unison settings** (pp. 47–48):
- **WIDTH** — stereo spread extent of the voices (higher = voices placed farther left/right; lower = narrower, centered). Units not stated (screenshot default 100).
- **RANGE** — extent of detuning around the central frequency (low = subtle chorusing; high = dramatic/dissonant spread). Units not stated (screenshot default 2). UNCLEAR: RANGE units (cents/semitones/normalized) not printed.
- **WT POS** (unison) — per-voice wavetable frame offset; modulating it morphs voices through different waveforms (p. 48). With unison WT POS up, multiple frames play simultaneously (p. 38).
- **WARP 1 / WARP 2** (unison) — spread the warp amount applied to each voice around the current WARP 1 / WARP 2 knob position (p. 48). (Panel screenshot labels these **WARP A / WARP B**, p. 46.)
- **DETUNE** knob — tuning offset +/- for the additional voices; only applicable when unison > 1 (p. 48). Example value 0.10 at 10 o'clock (p. 43). UNCLEAR: explicit detune units/range not printed (example implies a normalized 0–1-style value).
- **BLEND** knob — level offset of unison voices vs. the "central" voice(s): 1 center voice if odd count, 2 if even. Wet/dry mix between unison (wet) and non-unison (dry). **Default 75% = even blend between all voices**; only applicable when unison voices > 2 (p. 48).
- **Random phase (unison):** no separate unison random-phase control is documented in this section; per-voice phase randomization is handled by the oscillator-level RAND control (pp. 42–43).

### 1.7 Pan — p. 57
- `PAN` knob: placement of the waveform in the stereo field (left to right). Range/units not stated.

### 1.8 Level — p. 57
- `LEVEL` knob: output volume of the oscillator. Range/units (dB?) not stated.

Note: panel screenshots (pp. 46/49) also show OCT / SEM / FIN / CRS pitch fields, but their semantics are not described within pp. 37–57.

---

## 2. COMPLETE Warp Mode Table — pp. 49–56

General warp behavior (p. 49): default warp = **OFF**; click current setting to open mode menu; `< >` arrows cycle modes; after selecting a mode the corresponding knob sets the **depth**. Two warp slots: WARP 1 (left) and WARP 2 (right) (p. 56). In 2D single-frame view the waveform display shows warp effects for **Sync, Alt Warp, and Distortion** modes (p. 49).

Menu structure (screenshot, p. 49): `Off`, `Sync`, `Alt Warp ▸`, `Filter ▸`, `Distortion ▸`, `FM ▸`, `PD ▸`, `AM ▸`, `RM ▸`, `Swap A/B`.
(The table on p. 56 names the last item **Swap Warps**; the menu screenshot prints **Swap A/B** — same function.)

Per-mode WARP-knob semantics are only stated explicitly for the modes noted below; for all others the manual gives only the general rule "knob sets the depth" (p. 49). The only explicitly documented second parameter is Sync's **WARP Var** fader.

| Category | Warp Mode (as printed) | Description / semantics | WARP knob does | Var / second parameter | Stated math / units |
|---|---|---|---|---|---|
| — | **Off** | Warp function turned off. | n/a | — | — |
| — | **Sync** | Sync wavetable playback to an internal oscillator that restarts in sync with the original oscillator phase. Harmonious when original:internal pitch is a whole-number ratio (1:2, 1:5, …); other pitches can form a saw-wave at the end of each cycle. | Sets the **pitch of the internal oscillator**; increasing shifts harmonic content upward while retaining original pitch. | **WARP Var fader** appears below menu: smoothness from traditional "hard sync" to very soft "soft sync". | Whole-number pitch ratios 1:2, 1:5, etc. |
| Alt Warp | **Bend +** | Pinch (bend) waveform inwards, towards middle of wave cycle. | Depth (general). | — | — |
| Alt Warp | **Bend -** | Pull (bend) waveform outward, towards edges of wave cycle. | Depth (general). | — | — |
| Alt Warp | **Bend +/-** | Both of the above depending on knob value. | **12 o'clock (50%) = no change**; below/above bends -/+. | — | 50% = neutral. |
| Alt Warp | **PWM** | Push entire waveform to the left; classic PWM on square-type sounds (works on others too). | Depth (general). | — | — |
| Alt Warp | **Asym +** | Like Bend but bends the entire waveform to the right (not both duty-cycle halves separately). | Depth (general). | — | — |
| Alt Warp | **Asym -** | Bend entire waveform to the left. | Depth (general). | — | — |
| Alt Warp | **Asym +/-** | Bend entire waveform left or right. | Depth/direction (general). | — | — |
| Alt Warp | **Flip** | Instantaneous polarity flip (phase inversion) of the waveform. | Determines **where in the duty cycle the flip occurs**. | — | — |
| Alt Warp | **Mirror** | Mirror-image of waveform for second half of duty cycle; "octaved" quality from doubling waveform into both halves; always has an audible effect. | Behaves like **Asym +/- but on both halves independently**. | — | — |
| Alt Warp | **Remap 1** | Custom remapping of the wave cycle; pencil button opens an editable remap graph. Diagonal bottom-left→top-right = no change (y=x). | **Strength of remap: 0 (y=x) → 100% (full graph)**. | Editable graph (pencil button). | y=x identity; 0–100% blend. |
| Alt Warp | **Remap 2** | Mirrored remapping: same as Remap 1 but graph applied to each half of the waveform independently (symmetric remap without drawing symmetric shapes). | Strength (as Remap 1, implied). | Editable graph. | — |
| Alt Warp | **Remap 3** | Sinusoidal remapping (pre-made curve; no drawing needed). | Depth (general). | — | Sinusoidal curve. |
| Alt Warp | **Remap 4** | 4x remapping: like Remap 2 (mirrored) but graph applies four times; busier/nastier sound. | Depth (general). | Editable graph (implied). | Graph ×4. |
| Alt Warp | **Quantize** | Sample-and-hold-like sample-rate reduction applied to the waveform itself (not an SR Redux effect); aliasing follows pitch perfectly instead of fixed ringing pitch. | Depth (general). | — | — |
| Alt Warp | **Odd/Even** | Proportionally vertically scale waveform to emit only odd or even harmonics or a mixture. | **50% = original signal; 0% = odd harmonics only; 100% = even harmonics only** (octaving effect, first harmonic missing). | — | 0/50/100% landmarks. |
| Filter | **LPF** | Apply a low pass filter. | Depth (general). | — | — |
| Filter | **HPF** | Apply a high pass filter. | Depth (general). | — | — |
| Distortion | **Tube** | Emulate analog tube amplification; nonlinearities mimicking vacuum tubes → warm, harmonically rich, often smooth distortion. | Depth (general). | — | — |
| Distortion | **Soft Clip** | Gentle nonlinear compression; smoother, less aggressive than hard clipping; warmth without harsh artifacts. | Depth (general). | — | — |
| Distortion | **Hard Clip** | Aggressively limits signal by abruptly cutting peaks above a threshold; sharp, harsh distortion. | Depth (general). | — | Threshold mentioned, value not stated. |
| Distortion | **Diode 1** | Emulates analog diode clipping circuits (classic guitar pedals); warm and aggressive with diode-derived tonal character. | Depth (general). | — | — |
| Distortion | **Diode 2** | Sinusoidal transfer curve with increased hard clipping as drive increases. | Implied **drive** ("as drive is increased"). | — | Sinusoidal transfer curve. |
| Distortion | **Linear Fold** | Wavefolding: folds waveform back on itself when it exceeds an amplitude threshold; rich harmonics, complex/metallic/harsh character. | Depth (general). | — | Amplitude threshold mentioned, value not stated. |
| Distortion | **Sine Fold** | Wavefolding via a sine-based folding process; complex harmonics, smooth but dynamic, warm→aggressive timbres. | Depth (general). | — | Sine-based folding. |
| Distortion | **Zero-Square** | Signal below an amplitude threshold forced to zero; parts above threshold squared or drastically altered; sharp, harsh, harmonically rich. | Depth (general). | — | Threshold mentioned, value not stated. |
| Distortion | **Asym** | Asymmetric waveshaping: different distortion characteristics on positive vs. negative halves; unique harmonic profile, subtle warmth → complex overtones. | Depth (general). | — | — |
| Distortion | **Rectify** | Waveshaping that alters/"rectifies" the waveform, typically flipping or removing one half; harmonically rich, sometimes harsh/metallic. | Depth (general). | — | — |
| Distortion | **Sine Shaper** | Waveshaping via a sine function; nonlinear transform → smoother, rounded, musical/warm harmonics. | Depth (general). | — | Sine-function transfer. |
| Distortion | **Stomp Box** | Emulates classic guitar distortion/overdrive pedals; gritty, crunchy, saturated tones. | Depth (general). | — | — |
| Distortion | **Tape Sat.** | Emulates analog tape recording; soft-clipping saturation at higher levels; warmth, harmonic richness, vintage character. | Depth (general). | — | — |
| Distortion | **Soft Sat.** | Subtle, smooth, musical saturation; gently enhances harmonics without harshness; warmth/fullness/analog-like character. | Depth (general). | — | — |
| FM | **FM (B)** | Frequency modulation from another oscillator (printed as "FM (from other oscillator) For example, FM (B)"). Source must be enabled; its volume may be turned down when used purely as modulator. | Depth (general). | See Thru-Zero / Exp / Linear below. | — |
| FM | **FM (C)** | Same, from OSC C (printed "FM (from other oscillator) For example, FM (C)"). | Depth (general). | See below. | — |
| FM | **FM (Noise)** | FM from the noise oscillator. | Depth (general). | See below. | — |
| FM | **FM (Sub)** | FM from the sub oscillator. | Depth (general). | See below. | — |
| FM | **FM (Filter 1)** | FM from filter 1. | Depth (general). | See below. | — |
| FM | **FM (Filter 2)** | FM from filter 2. | Depth (general). | See below. | — |
| FM | **Thru-Zero** | Carrier keeps oscillating correctly when modulated into negative frequencies: instead of clamping at zero or reflecting, it **inverts phase and continues**; smooth continuous modulation; lush/metallic/bell-like tones. | Depth (general). | Listed as FM-category row; selection mechanism not stated. | Negative-frequency phase inversion. |
| FM | **Exp** | Exponential FM scaling curve: small modulator-amplitude changes → dramatic carrier-frequency changes at high depth; broader, brighter/harsher spectrum than linear FM. | Depth (general). | Listed as FM-category row. | Exponential scaling. |
| FM | **Linear** | Linear FM scaling: modulator affects carrier frequency proportionally; carrier maintains overall pitch under heavy modulation; smooth/clean/musical, bell-like tones/pads. **"Linear FM is thru-zero but with a clamp at zero"** (traditional "can't do thru-zero" FM). | Depth (general). | Listed as FM-category row. | Linear scaling; clamp at zero. |
| PD | **PD (B)** | Phase distortion from another oscillator (printed "PD (from other oscillator) For example, PD (B)"). Like FM but **phase** is modulated instead of frequency. Source must be enabled; volume can be turned down. | Depth (general). | — | — |
| PD | **PD (C)** | Same, from OSC C (printed "PD (from other oscillator) For example, PD (C)"). | Depth (general). | — | — |
| PD | **PD (Noise)** | PD from noise oscillator. | Depth (general). | — | — |
| PD | **PD (Sub)** | PD from sub oscillator. | Depth (general). | — | — |
| PD | **PD (Filter 1)** | PD from filter 1. | Depth (general). | — | — |
| PD | **PD (Filter 2)** | PD from filter 2. | Depth (general). | — | — |
| PD | **PD (Self)** | PD from the oscillator itself (self-modulation). | Depth (general). | — | — |
| AM | **AM (B)** | Amplitude modulation from another oscillator (printed "AM (from other oscillator) For example, AM (B)"). Like FM but **amplitude** modulated. Source must be enabled; volume can be turned down. | Depth (general). | — | — |
| AM | **AM (C)** | Same, from OSC C (printed "AM (from other oscillator) For example, AM (C)"). | Depth (general). | — | — |
| AM | **AM (Noise)** | AM from noise oscillator. | Depth (general). | — | — |
| AM | **AM (Sub)** | AM from sub oscillator. | Depth (general). | — | — |
| AM | **AM (Filter 1)** | AM from filter 1. | Depth (general). | — | — |
| AM | **AM (Filter 2)** | AM from filter 2. | Depth (general). | — | — |
| RM | **RM (B)** | Ring modulation from another oscillator (printed "RM (from other oscillator) For example, RM (B)"). Source must be enabled; volume can be turned down. | Depth (general). | — | — |
| RM | **RM (C)** | Same, from OSC C (printed "RM (from other oscillator) For example, RM (C)"). | Depth (general). | — | — |
| RM | **RM (Noise)** | RM from noise oscillator. | Depth (general). | — | — |
| RM | **RM (Sub)** | RM from sub oscillator. | Depth (general). | — | — |
| RM | **RM (Filter 1)** | RM from filter 1. | Depth (general). | — | — |
| RM | **RM (Filter 2)** | RM from filter 2. | Depth (general). | — | — |
| — | **Swap Warps** | Swap the WARP 1 mode (left) with the WARP 2 mode (right). (Menu screenshot prints this item as **Swap A/B**, p. 49.) | n/a (menu action). | — | — |

Warp-table notes:
- Category assignment verified against `-layout` extraction: **Filter = {LPF, HPF}**; **Tube is the first mode of the Distortion category** (p. 52), not Filter.
- No "Disperse" or other spectral-family warp modes are printed anywhere in pp. 37–57; the table ends at Swap Warps (p. 56).
- UNCLEAR: whether **Thru-Zero / Exp / Linear** are standalone FM submenu entries or a variant/Var selector for the FM (source) modes — the manual lists them as rows under category "FM (cont.)" without describing how they are selected.
- UNCLEAR: per-mode WARP knob semantics for modes other than Sync, Bend +/-, Flip, Mirror, Remap 1, Odd/Even (and Diode 2's implied drive) are not stated; only the general "knob sets depth" rule (p. 49) applies.
- UNCLEAR: exact menu label for the swap item ("Swap Warps" in table vs. "Swap A/B" in screenshot).

---

## 3. Sub Oscillator — pp. 123–127

Purpose: waveform pitched below the primary oscillators; adds low-end depth/weight; clean stable foundation (p. 123). Enable by clicking the header power button (turns green) (p. 124).

### 3.1 Pitch — p. 124
- **OCT** (octave) and **CRS** (coarse) controls alter pitch.
- **CRS**: continuous (**no snap**) semitone transpose; most useful as a modulation destination / automation parameter.
- UNCLEAR: OCT range (e.g., -2…+2?) and CRS range are not printed.

### 3.2 Waveform shapes — pp. 125–126 (ALL, exact names)
| Waveform (as printed) | Description summary |
|---|---|
| **Sine** | Pure fundamental only, no harmonics/overtones; cleanest sound; ideal deep focused sub-bass. |
| **Rounded Rect** | Square-wave variation with smoother high/low transitions (gentler edges); pulse-like but less harsh; some harmonic content, softer than square; balances sine purity and square richness. |
| **Triangle** | Linear rise/fall; emphasizes fundamental with small harmonic content, primarily odd harmonics; richer than sine, softer than square. |
| **Saw** | Sharp rise, abrupt drop; both odd and even harmonics; aggressive/gritty low end; can overpower a mix if unmanaged; fattens sound with depth + brightness. |
| **Square** | Sharp alternation between high/low states; rich in odd harmonics; bold, punchy, present low end; sharp transitions can sound harsh in low frequencies. |
| **Pulse** | Square variation where high and low states are not equal → asymmetrical waveform. |

Note: the manual prints **"Rounded Rect"** (not "Round Rect"). No pulse-width control for the Pulse shape is documented in this section. UNCLEAR: Pulse duty-cycle value/control not stated.

### 3.3 Phase — p. 127
- **PHASE** control: where playback begins at note trigger (same concept as elsewhere in Serum / sample start).
- Right-click PHASE → **Contiguous**: new notes continue with the phase of the previous note.
- No RAND control and no phase-memory drop-down are documented for the sub.
- UNCLEAR: sub phase range/units not stated; no explicit phase-lock-to-main-osc behavior is stated anywhere in pp. 123–127.

### 3.4 Pan — p. 127
- **PAN** knob: stereo placement (left to right).

### 3.5 Level — p. 127
- **LEVEL** knob: output volume of the sub oscillator.

---

## 4. Noise Oscillator — pp. 128–132

Nature: a **stereo sample player** with high-quality playback; factory-supplied noise samples plus user samples (p. 128). Also appears as a modulator in the WARP section of all three WT oscillators (FM / PD / AM / RM); turn its volume down when used purely as a modulator (p. 128). Enable via header power button (green) (p. 129).

### 4.1 Noise types — pp. 129–130
Presets loaded by clicking the sample name (menu) or `< >` arrows. There is a **separate category for noises named after colors**; the color table (p. 130) lists exactly four:
| Noise Color (as printed) | Stated spectral behavior |
|---|---|
| **White** | Equal energy at all frequencies; full audible spectrum **20 Hz–20 kHz** at equal intensity; constant hiss; bright/harsh. |
| **Pink** | Equal energy per octave; **3 dB less energy per octave** as frequency doubles; warmer, low-frequency emphasis. |
| **Brown** | Aka Brownian/red noise; energy falls at **6 dB per octave**; deep rumble, very little HF. |
| **Geiger** | Non-uniform spectrum; chaotic random clicks/bursts at unpredictable intervals (Geiger-counter-like). |

- UNCLEAR: the other factory noise sample names are not enumerated in this section (only the four color noises are tabulated).

### 4.2 Color-mode parameters ("color parameter") — p. 129
Available only when a noise color mode is selected:
- **STEREO** control: **0 = mono; 100 = no correlation between left and right signals**.
- **FILTER** knob: high- or low-pass the signal.
- UNCLEAR: FILTER knob taper/center behavior (e.g., bipolar LPF↔HPF with center off, cutoff units) not stated.

### 4.3 One Shot / Looping — p. 131
- Default: **loop** samples (highlighted looping button).
- **One shot** switch: sample stops when playback reaches end of file; button highlights when enabled.
- One-shot useful for attack transients / percussive punch.

### 4.4 Start — p. 131
- **START** control: phase start **as a percentage**; click-drag or double-click to type; effectively "sample start".
- Automatable → lo-fi "scratching" effect.

### 4.5 Random — p. 131
- **RAND** control: randomizes the start phase so noise differs per note (useful for chords). Range not stated.

### 4.6 Pitch / Fine — p. 132
- **PITCH** knob: base pitch/frequency; **default 50% = nominal pitch** (original pitch of the sound file, assuming the **keytrack switch** is off). A keytrack switch exists (behavior not detailed here).
- **FINE** knob: fine-tunes the pitch setting.
- UNCLEAR: PITCH/FINE ranges and units (semitones/cents) not printed; 50% default implies a bipolar knob but the law is not stated.

### 4.7 Pan / Level — p. 132
- **PAN** knob: stereo placement of the noise (left to right).
- **LEVEL** knob: output volume of the noise oscillator.

### 4.8 Sample loading — p. 130
- Noise sounds are **mono or stereo WAV files**.
- Load own sample: NOISE menu → **Load Sample** (file dialog), or drag a file from Finder (macOS) / Explorer (Windows) onto the oscillator waveform pane.
- **Embed in Preset** (NOISE menu): packages the noise sample with the preset when saving.
- Playback quality (p. 131): high-quality real-time interpolation (SSE2 + load-time pre-calculations); mono files use less CPU than stereo — don't export mono sources as stereo.

---

## 5. Consolidated UNCLEAR items

1. WT PHASE: full range not printed; degree display (180° screenshot) vs. percent references (0%/50%) relationship not stated (pp. 41–43, 46).
2. WT POS: knob law (linear/exponential frame mapping) and max-value semantics beyond "minimum = 1" not stated (p. 45).
3. Unison DETUNE: explicit units/range not printed (only example value 0.10 at 10 o'clock, p. 43).
4. Unison RANGE: units not printed (screenshot default 2, p. 46).
5. Unison WIDTH: units not printed (screenshot default 100, p. 46).
6. No dedicated unison random-phase control documented; per-voice randomization is via oscillator RAND (pp. 42–43, 46–48).
7. Warp: Thru-Zero / Exp / Linear — standalone FM submenu modes vs. FM variant selector not specified (pp. 54–55).
8. Warp: per-mode WARP knob semantics unstated for most modes (general "depth" rule only, p. 49); only Sync (Var fader), Bend +/- (50% neutral), Flip (position), Mirror (Asym+/- per half), Remap 1 (0–100% strength), Odd/Even (0/50/100%) are explicit.
9. Warp swap item naming: table "Swap Warps" (p. 56) vs. menu screenshot "Swap A/B" (p. 49).
10. Sub OCT and CRS ranges not printed (p. 124).
11. Sub Pulse: duty-cycle value/control not documented (p. 126).
12. Sub phase range/units not stated; no phase-lock behavior stated (p. 127).
13. Noise: non-color factory sample names not enumerated (pp. 129–130).
14. Noise FILTER knob (color modes): taper/center/cutoff units not stated (p. 129).
15. Noise PITCH/FINE ranges, units, and law not printed (50% = nominal default only); keytrack switch behavior not detailed (p. 132).
16. Noise RAND range not stated (p. 131).
17. PAN/LEVEL ranges/units not stated for WT, Sub, and Noise (pp. 57, 127, 132).
# B — Filter Modules & Mixer inventory (Serum 2 User Guide, pp. 133–151)

Source: `/home/zephyradmin/Documents/Serum 2 User Guide.pdf`, printed pages 133–151 (= physical PDF pages).
Extraction: `pdftotext -f 133 -l 151` (raw + `-layout`), page 136 rendered to image to verify table category cell boundaries.
Sections covered: "Using the Filter Modules" (pp. 133–143), "Using the Mixer" (pp. 144–151). No table spill beyond p. 151.

---

## 1. Complete filter type table

Printed categories: **Normal**, **Multi**, **Flanges**, **Misc**, **New** (pp. 135–139).
IMPORTANT (verified against rendered p. 136): the **Multi** category cell spans BOTH the dual-SVF row (LH/LB/…) AND the morphing-SVF row (LBH/LPH/LNH/BPN). The **Flanges** category begins at the Cmb L/Flg L/Phs L row. (The task brief assumed LBH/… were Flanges; the printed table puts them under Multi.)

Var = the context-dependent fourth knob ("FAT (and Others)", p. 142). "N/A" = printed as N/A. Slopes are "db per octave" as printed.

### Normal (pp. 135–136)

| Filter Type (as printed) | Expanded variants | Description / topology | Slope | Var parameter + function |
|---|---|---|---|---|
| MG Low 6/12/18/24 | MG Low 6, MG Low 12, MG Low 18, MG Low 24 | Ladder Low-Pass Filter. Topology based on filters made famous in classic Moog synthesizer designs. | 6/12/18/24 dB/oct (number = slope) | **FAT**: Add saturation to the filter resonance signal path. Taming effect on filter resonance; enriches resulting harmonic content. |
| Low 6/12/18/24 | Low 6, Low 12, Low 18, Low 24 | State-Variable Low-Pass Filter. | 6/12/18/24 dB/oct | **FAT**: same as above. |
| High 6/12/18/24 | High 6, High 12, High 18, High 24 | State-Variable High-Pass Filter. | 6/12/18/24 dB/oct | **FAT**: same as above. |
| Band/Peak/Notch 12/24 | Band 12, Band 24, Peak 12, Peak 24, Notch 12, Notch 24 | State-Variable Band/Peak/Notch Filter. | 12/24 dB/oct | **FAT**: same as above. |

### Multi (p. 136)

| Filter Type (as printed) | Expanded variants | Description / topology | Slope | Var parameter + function |
|---|---|---|---|---|
| LH/LB/LP/LN/HB/HP/HN/BP/BN/PP/PN/NN | LH, LB, LP, LN, HB, HP, HN, BP, BN, PP, PN, NN | Dual SVF Filters. First letter = primary, second = secondary (e.g. BP = Band+Peak). Resonance control applies equally to both filters. Letter key: L=Low, H=High, B=Band, P=Peak, N=Notch (inferred from Normal names; manual only gives the BP example). | Not printed (no numeric suffix in table; see UNCLEAR #3) | **FREQ**: Set the cutoff frequency of the second SVF filter. |
| LBH/LPH/LNH/BPN | LBH, LPH, LNH, BPN | Morphing SVF filters (e.g. Lowpass <-> Bandpass <-> Highpass). | Not printed | **MORPH**: Smoothly transition between the filter states. |

### Flanges (p. 136)

| Filter Type (as printed) | Expanded variants | Description / topology | Slope | Var parameter + function |
|---|---|---|---|---|
| Cmb L/Flg L/Phs L | Cmb L, Flg L, Phs L | Comb/Flanger/Phaser with a low-pass filter in the internal feedback circuit. Set MIX knob to 50% for best results. | Not printed | **LP FREQ**: Set the cutoff frequency of the low pass filter affecting the internal feedback circuit. |
| Cmb H/Flg H/Phs H | Cmb H, Flg H, Phs H | Comb/Flanger/Phaser with a high-pass filter in the internal feedback circuit. Set MIX knob to 50% for best results. | Not printed | **HP FREQ**: Set the cutoff frequency of the high-pass filter affecting the internal feedback circuit. |
| Cmb HL/Flg HL/Phs HL | Cmb HL, Flg HL, Phs HL | Comb/Flanger/Phaser with a high pass + low pass filter in the internal feedback circuit. Set MIX knob to 50% for best results. | Not printed | **HL WID**: Expand the bandwidth allowed through the internal feedback circuit around the filter cutoff frequency. |

### Misc (pp. 137–138)

| Filter Type (as printed) | Expanded variants | Description / topology | Slope | Var parameter + function |
|---|---|---|---|---|
| Low/Band/High EQ 6/12 | Low EQ 6, Low EQ 12, Band EQ 6, Band EQ 12, High EQ 6, High EQ 12 | Filters with morphable frequency responses. Extreme settings morph the response; e.g. Low EQ 12 blends from a high pass (db gain = 0) to a low shelf. Resonance has no effect on 6 dB/oct variations. | 6/12 dB/oct | **DB +/-**: Increase or decrease gain of the pass band. |
| Ring Mod/Ring Modx2 | Ring Mod, Ring Modx2 | Apply ring modulation to the input signal at a frequency set by the cutoff control. x2 variant features a second ring modulation. | Not printed | **SPREAD** (only available in the x2 filter variant): Control the distance between the first and second ring modulator frequencies. (No Var stated for base Ring Mod.) |
| SampHold/SampHold- | SampHold, SampHold- | Apply a sample-and-hold distortion. Minus variant outputs the difference of the sample-and-hold distortion and the input signal. | Not printed | N/A |
| Combs/Allpasses/Reverb | Printed as one combined entry (presumably Combs, Allpasses, Reverb members; see UNCLEAR #5) | Generate phase smearing through combinations of delays and all-pass filters. | Not printed | **DAMP**: Soften the feedback path of the filter. |
| French LP | French LP | Unique distorting low-pass filter. Responds non-linearly to input signals. | Not printed | **BOEUF**: A secondary resonance control. Combinations of primary and Boeuf resonance values produce unique results. |
| German LP | German LP | "Zero-Delay Feedback" low-pass filter. | Not printed | N/A |
| Add Bass | Add Bass | Phase-rotated low pass filter with a touch of drive. "Not a typical synth filter, but maybe you'll find a use!" | Not printed | **THRU**: Add a phase-rotated dry signal. |
| Formant-I/II/III | Formant-I, Formant-II, Formant-III | Formant 'vowel' filters. CUTOFF knob morphs between various formants (vocal-like characteristics). | Not printed | **FORMNT**: Shift the formants to generate a broader range of possible filter permutations. |
| Bandreject | Bandreject | Attenuate a specific range to very low levels; opposite effect of a band-pass filter. | Not printed | **WIDTH**: Adjust the overall width of the filter's attenuated "notch". |
| Dist.Comb 1/2 LP/BP | Dist.Comb 1 LP, Dist.Comb 1 BP, Dist.Comb 2 LP, Dist.Comb 2 BP | Combination comb filter and pass filter. Comb filter applied to the feedback path of the pass filter. Version 1 = positive feedback comb; version 2 = negative feedback comb. | Not printed | **COMBFRQ**: Set the frequency of the comb filter. |
| Scream LP/BP | Scream LP, Scream BP | High-feedback filter effect that can have a scream-like quality. | Not printed | **SCREAM**: Set the cutoff frequency for the feedback circuit. DRIVE knob affects amount of scream (raise DRIVE above 50% to hear the scream). |

### New (pp. 138–139)

| Filter Type (as printed) | Description / topology | Slope | Var parameter + function |
|---|---|---|---|
| Wsp | Circuit model of a classic synth filter that buzzes (and burbles!). | Not printed | **MORPH**: Blend between LPF/Notch/HPF. |
| DJ Mixer | Xfer freeware DJM filter plugin. | Not printed | N/A |
| Diffusor | All-pass diffusor stage for making things sound phasey and blurry in a cool way. (Printed "Diffusor"; preset string "Diffuser" — see mapping.) | Not printed | **STAGES**: Specify how many APF stages are used. |
| MG Ladder | Clean circuit model of classic transistor ladder VCF. | Not printed | **SMOOTH**: Slow the rate at which the cutoff is modulated. |
| Acid Ladder | Circuit model of a diode ladder VCF ubiquitous in acid music. | Not printed | **SMOOTH**: same. |
| EMS Ladder | Clean circuit model of the VCF that makes Dr. Who sounds. | Not printed | **SMOOTH**: same. |
| MG Dirty | MG Ladder, but all the distortion is there and you are overdriving the circuit. | Not printed | **PAIN**: How far you're holding a lighter from the circuit board (printed: "this is physically correct; not a joke"). |
| PZ SVF | Drawable filters. | Not printed | **SMOOTH**: Slow the rate at which the cutoff is modulated. |
| Comb 2 | Comb filter with crazy resonance and stuff. | Not printed | **FRQ2** (no function description printed). |
| Exp MM | Multimode (LPF/Notch/HPF) output from the classic synthesizer expander module. | Not printed | **MIX**: blends between LPF/Notch/HPF. |
| Exp BPF | BPF output from the classic synthesizer expander module. | Not printed | N/A |

Type count: Normal 18 variants; Multi 16 letter-combos (slope variants unprinted); Flanges 9; Misc 22 variants (24 if Combs/Allpasses/Reverb splits into 3); New 11.

---

## 2. Filter parameters (pp. 141–143)

Parameter list as stated (p. 141): cutoff, resonance, drive, pan, mix, level + per-type Var knob.

| Parameter | Control | Behavior / units / ranges as stated | Page |
|---|---|---|---|
| Cutoff | CUTOFF knob | Sets primary cutoff frequency (exceptions: vowels for formant filters). Numeric range and taper law NOT stated. | 141 |
| Keytrack | keytrack switch | Offsets cutoff using MIDI notes. With most filter types, one octave of MIDI = precisely one octave of filter frequency control. Tracks pitch of the first oscillator (OSC A, B, or C) with pitch tracking enabled (including portamento); if none, tracks input MIDI note number. | 141 |
| Resonance | RES knob | Sets resonance (feedback) of the filter circuit. Range NOT stated. Cutoff+resonance adjustable graphically by click-drag in filter display. | 142 |
| Drive | DRIVE knob | Increases gain into the filter circuit; imparts coloration (mild distortion). **Clean Mode** (right-click knob → context menu): pre-gain stages filter input **−24 dB** with **+24 dB boost post-filter**; reduces saturation and input drive in filter models. For Scream types, DRIVE > 50% produces the scream (p. 138). | 142 |
| Fat / Var | FAT knob (default) | FAT appears by default when type = MG Low 6 (Init preset). Knob identity changes with filter type per the table in §1. | 142 |
| Pan | PAN knob | Creates a cutoff offset between left and right signals (NOT stereo panning of output). Default **50% (12 o'clock) = no effect**. CCW (left): left-channel cutoff increases, right decreases. CW past 12: left cutoff decreases, right increases. Offset amount/range NOT stated. | 143 |
| Mix | MIX knob | Wet/dry amount. Default **100% = 100% wet**. Comb/Flanger/Phaser types: set 50% for best results (p. 136). Mixer note: MIX has **no effect for Combs-type filters**; recommended 100% for most filters (p. 149). | 143, 149 |
| Level | LEVEL slider | Filter output level **in decibels**. Range NOT stated. | 143 |

Filter display options (context, pp. 140–141): Frequency Response; Frequency Response & FFT; Phase Response & FFT. Right-click display for menu; Option/Alt-click cycles modes. (UI-only; no DSP impact stated.)

---

## 3. Filter routing (pp. 134, 145–146, 148–149)

- **Enable/bypass**: each filter module has a power button; click to enable/disable the filter entirely (p. 134). In the mixer, clicking a channel header enables that oscillator/filter **throughout Serum** (p. 145). An enabled filter appears **dimmed in the mixer until an oscillator signal is sent to it** (p. 148).
- **Filter-module input switches** (p. 134): per-filter switches select which sources feed it: **S** = SUB, **A** = OSC A, **B** = OSC B, **C** = OSC C, **N** = NOISE.
- **Oscillator channel routing menu** (mixer, p. 146), options:
  - **Filter** — route to the filter module; "Use the top knob to set how much of the signal is sent to FILTER 1 and FILTER 2." (Single knob governing sends to both filters; whether it is a balance/crossfade or two independent sends is not explicit — UNCLEAR #8.)
  - **Main** — route to main output; envelope button appears bottom-left of channel. Enabled: osc output level affected by **ENV 1**. Disabled: ENV 1 has no effect on level and "it terminates after the longest release of any of the envelopes" (free-running-ish behavior).
  - **Direct** — route to direct output, **bypassing the filter and effects sections**, outputting "clean" along with the main output; same envelope button as Main.
  - **None** — disable the source output.
- **Defaults** (p. 145): OSC A → FILTER 1; OSC B, OSC C, SUB, NOISE → MAIN.
- **Filter channel routing menu** (mixer, p. 149), options:
  - **Filter 1 or Filter 2** — route the filter's output to the *other* filter (this is the serial-chaining mechanism).
  - **Main** — same ENV 1 envelope-button behavior as oscillator Main (text says "oscillator output level" even in the filter table; quoted as printed).
  - **Direct** — direct output; envelope button as Main.
  - **None** — disable filter output.
- **Filter defaults** (p. 148): FILTER 1 and FILTER 2 → MAIN.
- **Serial/parallel**: no explicit "serial/parallel" switch is described in these pages. Serial = route one filter's output into the other via the "Filter 1 or Filter 2" menu option (p. 149). Parallel = both filters default to MAIN and sum there (p. 148); oscillators can also split signal between F1/F2 via the top knob (p. 146).
- Filter cutoff/resonance also graphically editable from the mixer's filter display (p. 148).

---

## 4. Mixer (pp. 144–151)

- **Access**: MIX tab (p. 144). Mixer shows only enabled elements; Init patch shows only OSC A (p. 145).
- **Channels / sources** (p. 144): SUB, OSC A, OSC B, OSC C, NOISE, FILTER 1, FILTER 2, plus **two internal Serum busses (BUS 1, BUS 2)**; MAIN and DIRECT output strips (pp. 150–151). **FX bus count = 2.**
- **Per-oscillator controls** (pp. 145–147): routing menu (Filter/Main/Direct/None, §3), **PAN** knob, **level** fader, **BUS 1 / BUS 2 send knobs**.
  - Pan: negative values = left, positive = right; double-click knob to type a value. Numeric range and pan law NOT stated.
  - Level: click-drag or double-click to type value. Units/range NOT stated for mixer levels (only the filter-module LEVEL slider is explicitly dB, p. 143).
  - Bus sends: to BUS 1, BUS 2, or both; drag knob or double-click to type value (p. 146). Send law (pre/post, dB vs %) NOT stated.
- **Channel label drag operations** (p. 145): Option/Alt-drag label → copy oscillator **without** modulations; Shift-Option/Shift-Alt-drag → copy **with** modulations; plain drag label→label → **swap** the two oscillators (including modulation assignments).
- **Filter channels** (pp. 148–149): routing menu (§3), BUS 1/BUS 2 sends, **PAN** (negative left / positive right), **MIX** (dry/wet blend; 100% recommended for most filters; **no effect for Combs-type filters**), **level**.
- **Bus channels** (p. 150): default BUS 1 and BUS 2 → MAIN. Routing options: **Main**, **Direct**, **Bus 1 or Bus 2** (route to the *other* bus — bus-to-bus serial routing possible). Per-bus **FX bypass button**: highlights **red** when the bus's FX module is bypassed. Per-bus **level** (drag or double-click to type).
- **Main / Direct strips** (p. 151): settable **MAIN and DIRECT levels** for the mix (drag or double-click to type). **FX bypass button on the main channel** (red when bypassing the corresponding FX module). No units/ranges/laws stated for these levels.
- **Bus rationale stated** (pp. 146–147): cohesion (shared reverb/delay space), precise wet/dry control via send levels, parallel processing (dry + processed simultaneously, e.g. parallel compression), CPU efficiency (one effect instance shared).
- **ENV 1 gating** (pp. 146, 149): Main/Direct channels expose an envelope button; enabled → level follows ENV 1; disabled → ENV 1 ignored, voice terminates after the longest release of any envelope.

---

## 5. Preset-file type string → manual mapping

| Preset string | Manual entry (page) | Notes |
|---|---|---|
| MgL24 | MG Low 24 (Normal, p. 135) | obvious |
| MgL18 | MG Low 18 (Normal, p. 135) | obvious |
| MgL6 | MG Low 6 (Normal, p. 135) | obvious; Init-preset default type (p. 142) |
| LadderMg | MG Ladder (New, p. 139) | obvious |
| LadderEMS | EMS Ladder (New, p. 139) | obvious |
| LadderAcid | Acid Ladder (New, p. 139) | obvious |
| DirtyMg | MG Dirty (New, p. 139) | obvious |
| H18 | High 18 (Normal, p. 136) | obvious |
| H12 | High 12 (Normal, p. 136) | obvious |
| H24 | High 24 (Normal, p. 136) | obvious |
| HP12 | Multi **HP** (High+Peak dual SVF, p. 136) + slope 12 | letter combo obvious; numeric slope suffix NOT printed in manual table (UNCLEAR #3) |
| L18 | Low 18 (Normal, p. 135) | obvious |
| L12 | Low 12 (Normal, p. 135) | obvious |
| L24 | Low 24 (Normal, p. 135) | obvious |
| B12 | Band 12 (Normal, p. 136) | obvious |
| B24 | Band 24 (Normal, p. 136) | obvious |
| LH12 | Multi **LH** (Low+High dual SVF, p. 136) + slope 12 | same slope caveat as HP12 |
| CombP | **UNCLEAR** (#1) | candidates: Comb 2 (p. 139), Dist.Comb 1 (positive-feedback comb, p. 138), or Combs member of Combs/Allpasses/Reverb (p. 137). No exact printed match. |
| Diffuser | Diffusor (New, p. 139) | spelling variant: manual prints "Diffusor", preset "Diffuser" |
| RM | Ring Mod (Misc, p. 137) | obvious abbreviation |
| Wsp | Wsp (New, p. 138) | exact |
| Reverb1 | Reverb member of "Combs/Allpasses/Reverb" (Misc, p. 137) | likely; manual prints one combined entry, "1" suffix unexplained (UNCLEAR #5) |
| Phase24P | **UNCLEAR** (#2) | no printed entry matches. Phasers print as Phs L / Phs H / Phs HL with no slope numbers; "24" and trailing "P" unexplained. |
| Exp | Exp MM or Exp BPF (New, p. 139) | ambiguous which (UNCLEAR #4); Exp MM is the multimode one |

---

## UNCLEAR items

1. **UNCLEAR: CombP** — which printed type does preset string "CombP" denote? No exact name match. Candidates: "Comb 2" (New, p. 139), "Dist.Comb 1 …" (positive-feedback comb, p. 138), or the "Combs" member of "Combs/Allpasses/Reverb" (p. 137).
2. **UNCLEAR: Phase24P** — no printed filter entry matches this preset string. Printed phaser types (Phs L/Phs H/Phs HL, p. 136) carry no slope numbers; what do "24" and trailing "P" encode (24 dB phaser? peak variant?)?
3. **UNCLEAR: Multi slope variants** — the Multi dual-SVF row prints letter combos (LH/LB/…/NN) with no 12/24 suffix, yet preset strings LH12/HP12 carry slope numbers. Do all 12 combos exist in 12 and 24 dB/oct variants? Manual table does not say.
4. **UNCLEAR: Exp** — does bare preset string "Exp" map to Exp MM or Exp BPF (both printed p. 139)?
5. **UNCLEAR: Combs/Allpasses/Reverb granularity** — printed as a single table entry (p. 137). Are these three distinct menu types (Combs, Allpasses, Reverb), and does preset "Reverb1" correspond to the Reverb member (what does the "1" suffix mean)?
6. **UNCLEAR: Cutoff range/law** — pp. 141–143 state no Hz min/max, no log/linear taper for CUTOFF; only keytrack 1-octave-per-octave behavior is given.
7. **UNCLEAR: Mixer level/pan/bus-send units & laws** — mixer levels, pan range, pan law, and bus-send law (dB? %, pre/post?) are not stated on pp. 144–151 (only filter-module LEVEL is explicitly dB, p. 143).
8. **UNCLEAR: osc→filter "top knob" semantics** — p. 146: "Use the top knob to set how much of the signal is sent to FILTER 1 and FILTER 2." One knob: is it a balance/crossfade between F1 and F2, or does it set two independent send amounts? Not explicit.
9. **UNCLEAR: "Combs-type filters" scope** — p. 149 says MIX has no effect for "Combs-type filters": does this cover Cmb L/H/HL, Comb 2, Dist.Comb 1/2, and the Combs member of Combs/Allpasses/Reverb, or only some?
10. **UNCLEAR: Comb 2 FRQ2 function** — Var name "FRQ2" is printed (p. 139) with no description of what it does.
11. **UNCLEAR: filter-channel ENV 1 wording** — the filter routing table (p. 149) reuses "oscillator output level" phrasing for the Main envelope button; presumably applies to the filter channel output, but printed text says oscillator.# Tide Feature Inventory — C: Serum FX ("Using Serum FX", Serum 2 User Guide pp. 152–182)

Source: `/home/zephyradmin/Documents/Serum 2 User Guide.pdf`, printed pages = physical PDF pages.
Section boundary verified: "Using Serum FX" starts p. 152; "Exploring Sound Modulation" starts p. 183.
Extended extraction: filter-type table referenced by the FX Filter module lives at pp. 135–139 ("Filter Types and Var Parameter Functions", under "Using the Filter Modules"); included below with its own page cites.
All control/mode names are exactly as printed. Values not stated in the manual are marked "not stated" — nothing invented.

---

## 1. FX Rack Architecture (pp. 152–160)

### Racks and channels (p. 153)
- Serum offers **three FX racks: MAIN, BUS 1, and BUS 2**. Each FX rack processes the audio signal on the corresponding channel. Tabs select the rack.
- The effects section has **13 different FX processors**, usable **in any order or combination, including multiple instances of the same processor**, plus **three types of splitter modules** that apply FX processing to a particular part of the signal (p. 152). (13 + 3 = 16 module types; matches the 16 preset keys.)
- UNCLEAR: maximum number of modules per rack is not stated.

### Signal flow / ordering (p. 155)
- After placing an FX module in the rack, all audio routed to MAIN passes through the module, **then to the master volume and output**.
- **Signal flow is top to bottom through the rack.** Modules are serial; reorder by click-drag in the list view (left) or rack view (right); a yellow line indicates the drop location (p. 156).
- The FX rack is a **DSP process operating on the sum output of the synth engine (not per voice)** — "the effects are monophonic" / "like plug-in inserts after Serum"; **paraphonic** behavior, especially with the filter effect. Per-voice mod sources (e.g. envelopes) modulate/retrigger FX parameters on **each new note** (p. 159).

### Views (pp. 152–153)
- FX tab opens the module. A button near top left expands the FX rack + list view (more rack space without scrolling); **Option-F (macOS) / Alt-F (Windows)** toggles expand/revert.

### Dry/wet vs enable/bypass behavior (p. 157)
- Every module has a **bypass button** (right of the module in both list and rack view). Clicking bypasses the module **in the signal routing**; button **highlights red** when bypassed.
- Bypass is intended for **temporary use** (A/B hearing a sound with/without an FX **without setting MIX to 100% dry**). To deactivate an effect permanently, **remove the module** from the rack (p. 157).
- **Option-click (macOS) / Alt-click (Windows)** on a bypass button **toggles bypass for all FX on the bus**; also works with the FX bypass buttons on the **MIXER page**.
- Per-module **MIX**: wet/dry amount, **0 = 100% dry, 100 = 100% wet** (stated identically for every module that has MIX). Per-module **LEVEL**: output level **in decibels** (range not stated).
- UNCLEAR: no global/master FX dry-wet or global FX level control is described in this section; only per-module MIX/LEVEL and per-bus bypass toggles (MIXER page buttons referenced but not detailed here).

### Presets and chains (pp. 154, 158, 160)
- **Rack presets** via presets drop-down menu; a preset populates the rack (including the list view). **Init** factory preset initializes an FX rack. Example shown: "Acid Dist Delay Rack Preset" (p. 154).
- **Save rack as preset**: save button → name dialog; saved by default in a standard user location (p. 158).
- **Rack right-click operations** (p. 158), exact names:
  - `<Select a module>` — add a module to the rack.
  - **Cut FX Bus** — remove all modules from current rack (movable to another rack via paste).
  - **Copy FX Bus** — copy all modules from current rack.
  - **Paste FX Bus** — paste rack clipboard into currently-selected rack.
  - **Clear FX Bus** — remove all modules from the selected rack.
  - **Lock FX Bus** — modules in the selected rack remain in place when changing presets (no modules loaded to that rack). **Modulation assignments to module parameters in the locked rack are cleared when changing presets.**
  - **Lock All FX Busses** — locks all FX busses as above.
  - **Load FX Bus** — load a user preset rack (dialog).
  - **Save FX Bus** — save current rack as user preset.
- **Module menu operations** (p. 160), exact names: **Factory** (load factory preset for the module), **Save FX Preset**, **Save as Default Preset** (default config when adding the same module type), **Duplicate FX Module**, **Remove FX Module**.
- **Adding modules**: "+" button → module list, or right-click rack → **Add FX Module** (p. 155).
- **Copying a module** (p. 156): **Option-drag / Alt-drag** = duplicate **without** modulations; **Shift-Option-drag / Shift-Alt-drag** = duplicate **with** assigned modulations.
- **Modulating FX parameters** (p. 159): most FX parameters are modulatable like synth controls; click-drag an **ENV or LFO** onto the destination.

---

## 2. Effect Inventory (16 modules)

Manual name → preset key mapping (all 16 covered):

| Manual display name | Preset key | Pages |
|---|---|---|
| Equalizer (EQUALIZER) | FXEQ | 169–170 |
| Compressor (COMPRESSOR) | FXComp | 162–164 |
| Reverb (REVERB) | FXReverb | 175–177 |
| Delay (DELAY) | FXDelay | 165–167 |
| Distortion (DISTORTION) | FXDistortion | 167–169 |
| Filter (FILTER) | FXFilter | 170–172 (+135–139 type table) |
| Convolve (CONVOLVE) | FXConv | 164–165 |
| Utility (UTILITY) | FXUtils | 182 |
| Chorus (CHORUS) | FXChorus | 162 |
| Hyper/Dimension (HYPER/DIMENSION) | FXHyperD | 173–174 |
| Bode (BODE) | FXBode | 161 |
| Phaser (PHASER) | FXPhaser | 174–175 |
| Flanger (FLANGER) | FXFlanger | 172–173 |
| Splitter L/H (SPLITTER L/H) | FXSplit | 177–178 |
| Splitter L/M/H (SPLITTER L/M/H) | FXSplit3 | 179–180 |
| Splitter MS (SPLITTER M/S) | FXSplitMS | 180–181 |

---

### 2.1 Bode → FXBode (p. 161)
Bode frequency shifter: shifts the frequency of an audio signal by a fixed amount (named after Harald Bode). Creates dissonance, phasing, movement.

Controls (exact names):
- **MONO INPUT** — enable to route mono input to the module.
- **SHIFT** — "the percentage of the range to which to apply the pitch shift." Right-click knob → **Retrig** context option: module restarts the effect for each new note.
- **RANGE** — the range of the bode shift. (Numeric range not stated.)
- **DIR** — direction of the bode shift; **center = both channels go in opposite directions**.
- **WIDTH** — with DIR, specifies whether both Bode channels (up and down) are used, or only a single channel.
- **DELAY** — the delay time. (Range not stated.)
- **BPM** — specifies whether the delay time is **synced to the BPM or measured in Hertz (Hz)**. (As printed; UNCLEAR: Hz for a delay *time* is unusual — presumably a rate; manual gives no further detail.)
- **FEED** — amount of delay fed back into the Bode shifter; can produce pitched delays. (Feedback path: delay → shifter input.)
- **BALANCE** — the delay input mix between a down- and up-shifted signal.
- **BLUR** — creates chorus and wow/flutter effects.
- **MIX** — 0 (100% dry) to 100 (100% wet).
- **LEVEL** — output level in dB.

Modes: none listed. Sync: BPM toggle on delay. No numeric ranges stated for any knob.

---

### 2.2 Chorus → FXChorus (p. 162)
**Four-voice chorus, two left and two right chorus taps.**

Controls:
- **RATE** — units depend on BPM: **BPM on → snaps to musical time, from 8 bars to 1/32nd note; BPM off → Hertz, between 0 Hz and 20 Hz**.
- **BPM** — sync chorus to host BPM (see RATE).
- **DELAY 1** — delay **in milliseconds** between dry signal and first stereo pair of chorus voices. (Range not stated.)
- **DELAY 2** — delay in ms between dry signal and second pair of chorus voices. (Range not stated.)
- **DEPTH** — how much the chorus LFO modulates the delay times (pitch warble amount).
- **FEEDBACK** — feedback of chorus voices: how much chorus voice output appears back at the input of the chorus module; more pronounced "ringing".
- **LPF/HPF** — cutoff frequency **in Hz** of the low pass/high pass filter **after the chorus wet effect** (post-chorus filtering); click the label to toggle between LPF and HPF. (Range not stated.)
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Modes: LPF/HPF toggle on the output filter. Signal flow: dry + 4 modulated taps → feedback into module input → LPF/HPF on wet → MIX.

---

### 2.3 Compressor → FXComp (pp. 162–164)
Reduces volume of loud sounds / amplifies quiet sounds (dynamic-range compression).

**MODE** (exact names): **SINGLE** or **MULTIBAND**.
- **SINGLE** — single-band compressor; affects entire spectrum as one unified band, uniform compression.
- **MULTIBAND** — splits signal into multiple frequency bands, each compressed independently; becomes a **multiband upwards/downwards compressor** ("an extreme setting"). Bands separately user-adjustable; modulations assignable via the modulation matrix (e.g. side-chain just the low end away from kick/bass).

Controls:
- **THRESH** — threshold **in dB**; **knob 0 = 0 dB** (no compression unless input overloaded); **knob 100% = −120 dB** (almost always compressing). Typical ~middle (e.g. around −12 dB).
- **RATIO** — strength of gain reduction; typical compression **2:1 to 4:1**. **At maximum, "Limit" appears**: a completely different DSP circuit — **a true peak limiter, not a compressor**. In Limit mode: **attack time range changes to 0–10 ms** and **makeup gain range changes to 0–36 dB**. Limit can introduce **latency**; right-click knob → **Limiter Latency Comp** to report latency to the host.
- **ATTACK** — time **in milliseconds** for gain reduction to engage. (Compressor-mode range not stated; limiter mode 0–10 ms.)
- **RELEASE** — "the amount of time for the gain reduction to be removed." (Units/range not stated; UNCLEAR: presumably ms like ATTACK, but manual does not say.)
- **GAIN** — makeup gain; **approximately 30 dB of boost for the compressor, 36 dB for the limiter**.
- **X-LOW** — (MULTIBAND only) low crossover for the multiband split. (Units/range not stated.)
- **BELOW** — (MULTIBAND only) compression ratio **below** the threshold (upward compression).
- **X-HIGH** — (MULTIBAND only) high crossover for the multiband split.
- **H** — (MULTIBAND only) high band gain.
- **M** — (MULTIBAND only) mid band gain.
- **L** — (MULTIBAND only) low band gain.
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Numeric laws: THRESH 0→0 dB / 100%→−120 dB; RATIO max = Limit (peak limiter); Limit attack 0–10 ms; makeup ≈30 dB (comp) / 0–36 dB (limiter).

---

### 2.4 Convolve → FXConv (pp. 164–165)
Convolution: applies the impulse response (IR) of a selected signal (room reverb or filter characteristic) to the sound; convolution reverb or sound-blending.

Controls:
- **IMPULSE** — menu of impulse responses; **< > arrows** advance modes without opening the menu. External IRs: drag-drop files onto the IR display or **Load IR** context option (outside the Serum 2 Presets folder). Then **Embed in Preset** option appears (embed icon top right of IR display) — embeds IR into the preset, like oscillators.
- **SIZE** — stretch or contract the impulse. (Range/law not stated.)
- **TONE** — filter the impulse. (Range not stated.)
- **ϕ MIN** — convolution minimum phase: converts IR to a minimum-phase representation, **frequency response unchanged, echoing eliminated**. (Printed with phi symbol "ϕ MIN"; UNCLEAR: knob vs toggle not stated.)
- **PRE-DLY** — convolution pre-delay; offsets the impulse in time.
- **BPM** — whether pre-delay is **synced (BPM) or millisecond based**.
- **ATTACK** — convolution attack; fade in the impulse.
- **DECAY** — convolution decay; shorten the impulse.
- **DAMP** — shorten the high frequency of the impulse.
- **IR GAIN** — the impulse volume.
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Modes: none named beyond the IR selection. No numeric ranges stated.

---

### 2.5 Delay → FXDelay (pp. 165–167)
Records input, plays it back after a period; repeats via feedback → repeating, decaying echo.

**MODE** (exact names):
- **NORMAL** — standard stereo delay, independent left and right channels/times.
- **PING-PONG** — outputs of left and right delays feed into one another.
- **TAP-> DELAY** — both delays mono and in series: left signal fires once with **no feedback (tap)**, then right signal operates as a typical delay (**feedback applied here**).
- **High Quality** option — renders module output in higher quality (mentioned within MODE description).

Controls:
- **Delay Times** — two settings per channel (L and R): upper input = **base delay time**; lower box = **scalar offset**. **1.1 = 110% of the base value**. Dragging lower inputs displays **Trip at 133% (1.333)** and **Dot at 150% (1.5)** for quick triplet/dotted values.
- **BPM/MS** — delay times in **tempo-based units (e.g. quarter note) or milliseconds**.
- **LINK** — right-channel delay times linked to (kept the same as) left channel.
- **FEEDBACK** — amount of delayed signal appearing back at the delay input; controls number of audible repeats.
- **FREQ (Frequency)** — filter cutoff frequency **in Hertz** for the delay filter.
- **Q (Resonance)** — bandwidth for the delay filter (how much low pass and high pass are applied). **Inverted law vs standard Q: maximum value = minimum filtering / maximum bandwidth.**
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Display interaction (p. 167): drag in the delay-filter display sets frequency and Q simultaneously; double-click toggles a real-time frequency overlay.
UNCLEAR: maximum delay time (ms ceiling or longest note value) not stated; delay-filter placement in feedback path not explicitly stated (filter described as "the delay filter").

---

### 2.6 Distortion → FXDistortion (pp. 167–169)
**13 types of distortion, including two dual-waveshaper modes** for custom distortion.

Controls:
- **MODE** — menu of distortion types, **Tube by default**; **< > arrows** advance modes.
  - Named in this section: **Tube** (default), **Downsample**, **X-Shaper**, **X-Shaper (Asym)**.
  - UNCLEAR: the full list of 13 distortion types is NOT enumerated in this section or anywhere else in the guide. (The oscillator WARP "Distortion" category list on pp. 51–54 — Tube, Soft Clip, Hard Clip, Diode 1, Diode 2, Linear Fold, Sine Fold, Zero-Square, Asym, Rectify, Sine Shaper, Stomp Box, Tape Sat., Soft Sat. — is a different feature and must not be assumed identical.)
- **OFF/PRE/POST** — switch enabling filtering, set to **pre-distortion (PRE)** or **post-distortion (POST)** (or OFF).
- **TYPE** — filter type: drag the red control left↔right to **morph from low pass to bandpass to high pass**.
- **FREQ** — cutoff frequency of the filter (when enabled). Double-click field → text box for exact value. Right-click knob → **Key Track**: frequency follows played note pitch proportionally (higher notes → higher frequency); disabled = fixed frequency. (Range not stated.)
- **Q** — filter resonance (when enabled). Double-click for text entry. High values → squelchy feedback.
- **DRIVE** — generally the gain boost for the distortion, **exceptions**:
  - **Downsample** (printed as "Downsample filter type"): DRIVE controls the **sample rate reduction amount**.
  - **X-Shaper / X-Shaper (Asym)**: DRIVE **morphs between the two waveshapes** — **0% = waveshaper A, 100% = waveshaper B**.
  - Drive also settable by dragging up/down in the graphic display.
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

**X-Shaper (Dual Waveshaper) details (p. 169):**
- Selecting X-Shaper shows **Edit A** and **Edit B** buttons below the menu; each opens a pop-up **X-Y graph editor** (X = input level, Y = remapped output level).
- **X-Shaper is symmetric**: lower-left point = silence (**−INF dB** input and output); top-right = highest level (**0 dB** input and output).
- **X-Shaper (Asym) is asymmetric**: **middle of graph = silence (−INF dB in/out)**; top-right = highest positive value; lower-left = highest possible negative value. Brings out **even-order harmonics** (guitar-amp-like: one pole distorts, the other relatively undistorted).

Signal flow: optional filter PRE or POST distortion; DRIVE → waveshaper(s); MIX wet/dry.

---

### 2.7 Equalizer → FXEQ (pp. 169–170)
**Two-band parametric** EQ. Each band has a **three-state switch**:
- Left band (**LF**): **low shelf, peaking, or high pass**.
- Right band (**HF**): **high shelf, peaking, or low pass**.

Controls:
- **FREQ (L)** — frequency **in Hz** for the low EQ band. (Range not stated.)
- **Q (L)** — Q (resonance) for the low band.
- **GAIN (L)** — gain boost/cut **in dB** for the low band; **no effect when High Pass selected** for the low band. (Range not stated.)
- **FILTER TYPE** — icons select **Shelf, Peak, or High Pass** (left) and **Shelf, Peak, or Low Pass** (right).
- **FREQ (R)** — frequency in Hz for the high band.
- **Q (R)** — Q (resonance) for the high band.
- **GAIN (R)** — gain boost/cut in dB for the high band; **no effect when Lowpass selected** for the high band.
- **LEVEL** — output level in dB.

Note: **no MIX knob listed** for EQUALIZER (only LEVEL). UNCLEAR: EQ frequency ranges, gain dB ranges, and Q ranges not stated anywhere in this section.

---

### 2.8 Filter → FXFilter (pp. 170–172; type table pp. 135–139)
Operates **identically to the per-voice synth filter on the main OSC tab, but runs as a master effect** (paraphonic).

Controls:
- **TYPE** — menu of filter types, **MG Low 6 by default**; < > arrows advance. References "Filter Types and Var Parameter Functions" (pp. 135–139; full table below).
- **CUTOFF** — primary cutoff frequency (exceptions: vowels for formant filters). Right-click → **Key Track** (cutoff follows note pitch proportionally; disabled = fixed). Envelope on this knob recreates paraphonic vintage behaviors. (Range not stated.)
- **RES** — resonance (feedback) of the filter circuit.
- **DRIVE** — gain into the filter circuit; mild distortion/coloration. Right-click → **Clean Mode**: **pre-gain stages the filter input −24 dB, with a +24 dB boost post-filter** (reduces saturation/input drive in the filter models, p. 142).
- **VAR knob** — variable function per filter type. Names as printed in the FX section (p. 171): **FAT / FREQ / MORPH / LP FRO / HP FRO / HL WID / LP FRO / DB +/- / SPREAD / DAMP / BOEUF / THRU / FORMNT / WIDTH / COMBFRO / SCREAM / STAGES / SMOOTH / PAIN / FRO2**. (Manual prints "LP FRO" twice; the p. 135–139 table spells the comb vars **COMBFRQ** and **FRQ2**, and lists **MIX** as the Var for Exp MM, absent from the FX list. UNCLEAR: which spellings are canonical — likely manual typos; both recorded.)
- **PAN** — cutoff offset between L/R. **Default 50% (12 o'clock) = no effect.** Counter-clockwise: **left cutoff increases, right decreases**; clockwise past 12: left decreases, right increases.
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Display (pp. 171–172): drag in filter display adjusts cutoff+resonance together; right-click display → options **Frequency Response**, **Frequency Response & FFT**, **Phase Response & FFT**; Option/Alt-click cycles display modes.

**Filter types table (pp. 135–139, "Filter Types and Var Parameter Functions"; referenced by FXFilter TYPE):**

| Category | Filter Type (as printed) | Description (abridged) | Var Function |
|---|---|---|---|
| Normal | **MG Low 6/12/18/24** | Ladder low-pass (Moog-style topology); number = dB/octave slope | **FAT**: saturation in resonance signal path (tames resonance, enriches harmonics) |
| Normal | **Low 6/12/18/24** | State-variable low-pass; number = dB/oct slope | FAT (as above) |
| Normal | **High 6/12/18/24** | State-variable high-pass; number = dB/oct slope | FAT |
| Normal | **Band/Peak/Notch 12/24** | State-variable band/peak/notch | FAT |
| Normal | **Multi: LH/LB/LP/LN/HB/HP/HN/BP/BN/PP/PN/NN** | Dual SVF filters; first letter primary, second secondary (e.g. BP = Band+Peak); resonance applies equally to both | **FREQ**: cutoff of second SVF filter |
| Flanges | **LBH/LPH/LNH/BPN** | Morphing SVF (Lowpass↔Bandpass↔Highpass) | **MORPH**: smooth transition between filter states |
| Flanges | **Cmb L/Flg L/Phs L** | Comb/Flanger/Phaser with low-pass in internal feedback circuit; set MIX to 50% for best results | **LP FREQ**: cutoff of LP in feedback circuit |
| Flanges | **Cmb H/Flg H/Phs H** | Comb/Flanger/Phaser with high-pass in internal feedback; MIX 50% best | **HP FREQ**: cutoff of HP in feedback circuit |
| Flanges | **Cmb HL/Flg HL/Phs HL** | Comb/Flanger/Phaser with HP+LP in internal feedback; MIX 50% best | **HL WID**: expand bandwidth through feedback circuit around cutoff |
| Misc | **Low/Band/High EQ 6/12** | Morphable frequency responses; number = dB/oct slope; resonance has no effect on 6 dB variants; extreme settings morph response (e.g. Low EQ 12 blends high pass at 0 dB gain → low shelf) | **DB +/-**: increase/decrease pass-band gain |
| Misc | **Ring Mod/Ring Modx2** | Ring modulation of input at frequency set by cutoff; x2 variant has second ring mod | **SPREAD** (x2 only): distance between first and second ring-mod frequencies |
| Misc | **SampHold/SampHold-** | Sample-and-hold distortion; minus variant outputs difference of S&H distortion and input | N/A |
| Misc | **Combs/Allpasses/Reverb** | Phase smearing via combinations of delays and all-pass filters | **DAMP**: soften feedback path |
| Misc | **French LP** | Unique distorting lowpass; nonlinear response to input | **BOEUF**: secondary resonance control |
| Misc | **German LP** | "Zero-Delay Feedback" low-pass | N/A |
| Misc | **Add Bass** | Phase-rotated low pass with a touch of drive | **THRU**: add phase-rotated dry signal |
| Misc | **Formant-I/II/III** | Formant 'vowel' filters; CUTOFF morphs between formants | **FORMNT**: shift formants |
| Misc | **Bandreject** | Attenuate a specific range (opposite of band-pass) | **WIDTH**: width of attenuated notch |
| Misc | **Dist.Comb 1/2 LP/BP** | Comb + pass filter; comb (v1 positive feedback, v2 negative feedback) applied to feedback path of pass filter | **COMBFRQ**: frequency of comb filter |
| Misc | **Scream LP/BP** | High-feedback filter, scream-like quality | **SCREAM**: cutoff for feedback circuit; DRIVE affects scream amount (raise DRIVE above 50% to hear it) |
| New | **Wsp** | Circuit model of classic synth filter that buzzes/burbles | **MORPH**: blend LPF/Notch/HPF |
| New | **DJ Mixer** | Xfer freeware DJM filter plugin | N/A |
| New | **Diffusor** | All-pass diffusor stage (phasey/blurry) | **STAGES**: number of APF stages |
| New | **MG Ladder** | Clean circuit model of classic transistor ladder VCF | **SMOOTH**: slow rate of cutoff modulation |
| New | **Acid Ladder** | Circuit model of diode ladder VCF (acid music) | SMOOTH |
| New | **EMS Ladder** | Clean circuit model of the VCF that makes Dr. Who sounds | SMOOTH |
| New | **MG Dirty** | MG Ladder with distortion, overdriving the circuit | **PAIN**: "how far you're holding a lighter from the circuit board" |
| New | **PZ SVF** | Drawable filters | SMOOTH |
| New | **Comb 2** | Comb filter with crazy resonance | **FRQ2** |
| New | **Exp MM** | Multimode (LPF/Notch/HPF) from classic synth expander module | **MIX**: blends LPF/Notch/HPF |
| New | **Exp BPF** | BPF output from classic synth expander module | N/A |

Keytrack detail from the filter chapter (p. 141): with keytrack enabled, one octave of MIDI ≈ one octave of filter frequency for most types; tracks pitch of first oscillator (OSC A/B/C) with pitch tracking enabled (incl. portamento), else input MIDI note number. UNCLEAR: whether this oscillator-pitch-tracking detail applies to the FX master filter (FX section only says "proportion to the pitch of the note played").

---

### 2.9 Flanger → FXFlanger (pp. 172–173)
Cyclically varying phase shift into one of two identical copies of a signal, then recombining them.

Controls:
- **RATE** — **BPM on → snaps to musical time, 8 bars to 1/32nd note; BPM off → 0 Hz to 20 Hz**.
- **BPM** — sync flanger sweep to host BPM.
- **DEPTH** — how much the flanger LFO influences the sound (depth of flanging).
- **FEEDBACK** — feedback of the flanger circuit; more pronounced "ringing".
- **PHASE** — stereo phase offset of LFO influence (left/right flange offset). **0% = both L and R same frequency; 50% = 180 degrees** (opposite; sweep rises left while falling right, or vice versa).
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Modes: none. Numeric laws: RATE 0–20 Hz / 8 bars–1/32; PHASE 50% = 180°.

---

### 2.10 Hyper/Dimension → FXHyperD (pp. 173–174)
**HYPER/DIMENSION** is a **micro-delay chorus with a variable number of voices (1–7)**; can retrigger on every MIDI note (unison simulation). CPU tip: use HYPER as alternative to high unison settings.

**HYPER controls:**
- **RATE** — speed at which hyper voices oscillate sharp/fat in pitch. (Units/range not stated; UNCLEAR: no BPM toggle listed for HYPER.)
- **UNISON** — number of chorus voices; **set to 0 to use only DIMENSION, not HYPER**. (Module description: 1–7 voices.)
- **DETUNE** — amount/depth of hyper voice oscillations (sharp/fat in pitch).
- **RETRIG** — when on, resets all hyper voices to start from a zeroed-pitch offset; "laser-like zap" per note-on (useful on monophonic patches).
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

**DIMENSION effect:** pseudo-stereo effect of **four delay lines summed out-of-phase, slowly amplitude-modulated** for subtle motion; adds perceived width to mono signals.

**DIMENSION controls:**
- **SIZE** — adds an extra layer of phased delays. (Range not stated.)
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

UNCLEAR: whether HYPER and DIMENSION share one MIX/LEVEL pair or have separate ones (manual lists MIX/LEVEL in both control tables); no explicit Hyper↔Dimension signal-flow ordering stated.

---

### 2.11 Phaser → FXPhaser (pp. 174–175)
Filters a signal by creating a series of peaks and troughs in the frequency spectrum.

Controls:
- **RATE** — **BPM on → musical time, 8 bars to 1/32nd note; BPM off → 0 Hz to 20 Hz**.
- **BPM** — sync phaser sweep to host BPM.
- **POLES** — number of stacked phaser poles. (Allowed values/range not stated.)
- **DEPTH** — how much the phaser LFO influences the sound.
- **DEPTH 2** — the offset between phaser stages.
- **FREQ** — base frequency for the phaser effect. (Units/range not stated.)
- **FEEDBACK** — feedback of the phaser circuit; higher = more pronounced "ringing".
- **PHASE** — stereo phase offset of LFO influence; **0% = L/R same frequency; 50% = 180 degrees** (opposite sweeps).
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Modes: none.

---

### 2.12 Reverb → FXReverb (pp. 175–177)
Plate and hall reverb using a **modified version of the Tal Reverb algorithm (courtesy of Togu Audio Line)**.

**TYPE** — menu of reverb types, **PLATE by default**; < > arrows advance. Types (exact names, from the Style column): **PLATE, HALL, VINTAGE, NITROUS, BASIN**.

Per-type controls (verified against layout extraction; WIDTH belongs to PLATE):

**PLATE** (p. 175):
- **LO CUT** — suppress lows; **0% = no effect, 100% = no lows at all**.
- **HI CUT** — suppress highs; **0% = no effect, 100% = no highs at all**.
- **SIZE** — the length of the reverb. (Range not stated.)
- **PRE-DLY** — the offset time for the reverb. (Units not stated for PLATE.)
- **DAMP** — additional high-frequency cut; knob controls how fast HF attenuation occurs; **0% = no damping, 100% = maximum damping**.
- **WIDTH** — expand/collapse stereo width of the reverb; **100% = maximum width**.

**HALL** (pp. 175–176):
- **LO CUT**, **HI CUT** — same 0%/100% law.
- **SIZE** — the room size (**reverb time + dimension**).
- **PRE-DLY** — time **in milliseconds** before reverberation occurs (separates transient from reverb; can create delay-like echo).
- **DECAY** — amount of decay **in milliseconds**. (Range not stated.)
- **SPIN RATE** — speed of the LFO used to modulate time differences.
- **SPIN DEPTH** — modulate time differences with an LFO (movement within the reverb).

**VINTAGE** (p. 176):
- **LO CUT**, **HI CUT** — same law.
- **SIZE** — length of the reverb.
- **PRE-DLY** — milliseconds before reverberation.
- **ER SIZE** — length of the early reflection part of the reverb.
- **DECAY** — decay in milliseconds.
- **DAMP** — speed at which high frequencies decay.
- **DIFF A** — diffusion of the reverb.
- **DIFF B** — dampen the diffusion stage of the reverb.
- **CHORUS** — dual value: **top = speed the reverb is modulated; bottom = pitch depth of modulation**.

**NITROUS** (pp. 176–177):
- **LO CUT**, **HI CUT** — same law.
- **SIZE** — length of the reverb.
- **PRE-DLY** — offset time for the reverb.
- **FEEDBACK** — amount of reverb fed back into the input signal.
- **DIFFUSION** — diffusion of the reverb.
- **MODE** — nitrous mode, exact names: **Space, Marble, Rectangle, Hexagon, Box**.
- **CHORUS** — top = modulation speed; bottom = pitch depth.

**BASIN** (p. 177):
- **LO CUT**, **HI CUT** — same law.
- **SIZE** — length of the reverb.
- **PRE-DLY** — offset time for the reverb.
- **FEEDBACK** — amount of reverb fed back into the input signal.
- **CHORUS** — top = modulation speed; bottom = pitch depth.

**Common to all types:** **MIX** (0–100 dry→wet), **LEVEL** (dB).

Numeric laws stated: LO CUT/HI CUT/DAMP/WIDTH 0–100% endpoint semantics; HALL & VINTAGE PRE-DLY and DECAY in ms. UNCLEAR: no numeric ranges/ceilings for SIZE, DECAY, PRE-DLY, SPIN, ER SIZE, DIFF, FEEDBACK, CHORUS anywhere in the section; no BPM-sync option listed for reverb pre-delay.

---

### 2.13 Splitter L/H → FXSplit (pp. 177–178)
Divides audio into **low and high frequency bands**; dedicated FX rack per band. List view shows both racks; rack view shows only the selected one (click **LOWS** or **HIGHS** panel).

Controls:
- **LOWS** — panel; right-click → add FX modules to build the low-end rack; modules appear below the SPLITTER L/H main module. **Bypass button in LOWS panel bypasses the low-end rack.**
- **SPLIT FREQ** — crossover frequency for the low and high bands. (Units/range not stated.)
- **HIGHS** — panel; same behavior for the high-end rack, with its own bypass button.
- **LEVEL** — output level in dB.

No MIX knob listed. Signal flow: split at SPLIT FREQ → independent serial racks per band → recombine (recombination not explicitly described).

---

### 2.14 Splitter L/M/H → FXSplit3 (pp. 179–180)
Divides audio into **low, mid, and high bands**; three independent racks (**LOWS, MIDS, HIGHS** panels; list view shows all three; rack view shows selected).

Controls:
- **LOWS** — low-end rack panel with bypass button.
- **SPLIT FREQ** (first) — crossover frequency for the **low and mid** bands.
- **MIDS** — mid-band rack panel with bypass button. (Manual text for MIDS says "finish building the low-end rack" — apparent copy/paste typo; function is the mid rack.)
- **SPLIT FREQ** (second) — crossover frequency for the **mid and high** bands.
- **HIGHS** — high-end rack panel with bypass button.
- **LEVEL** — output level in dB.

No MIX knob listed. Two independent crossover frequencies.

---

### 2.15 Splitter MS → FXSplitMS (pp. 180–181)
**SPLITTER M/S** divides audio into **mid and side bands**; two independent racks (**MID**, **SIDE** panels; list view shows both; rack view shows selected). Process mid for focus/presence, side for depth/width.

Controls:
- **MID** — mid-band rack panel; right-click to add modules; **bypass button bypasses the mid-band rack**.
- **SIDE** — side-band rack panel; same, with bypass.
- **LEVEL** — output level in dB.

No MIX, no crossover/frequency parameter listed. UNCLEAR: M/S encode/decode details (e.g. whether side gain/width scaling exists) not stated.

---

### 2.16 Utility → FXUtils (p. 182)
Utility functions: polarity inversion, basic low/high pass filters, stereo width and balance, and more.

Controls:
- **POLARITY INV** — invert polarity of the audio signal **on the left and right channel respectively** (per-channel).
- **LPF** — the low pass filter. (Range/slope not stated.)
- **HPF** — the high pass filter. (Range/slope not stated.)
- **MONO BASS/FREQ** — enable for mono bass: forces frequencies **below the threshold (set with FREQ)** to be monophonic.
- **WIDTH** — the stereo width. (Range/law not stated.)
- **PAN** — the stereo balance.
- **MIX** — 0–100 dry→wet.
- **LEVEL** — output level in dB.

Modes: none named. No numeric ranges stated.

---

## 3. Stated Numeric Laws (consolidated)

| Law | Value as printed | Where |
|---|---|---|
| MIX (all modules with MIX) | 0 = 100% dry, 100 = 100% wet | every module table |
| LEVEL (all modules) | decibels (range not stated) | every module table |
| Chorus/Flanger/Phaser RATE, BPM on | snaps to musical time, **8 bars → 1/32nd note** | pp. 162, 172, 174 |
| Chorus/Flanger/Phaser RATE, BPM off | **0 Hz – 20 Hz** | pp. 162, 172, 174 |
| Flanger/Phaser PHASE | 0% = L/R same; **50% = 180°** | pp. 173, 174 |
| Compressor THRESH | knob 0 = **0 dB**; 100% = **−120 dB** | p. 163 |
| Compressor RATIO | typical **2:1–4:1**; max = **Limit** (true peak limiter, different DSP) | p. 163 |
| Limit mode ATTACK | **0–10 ms** | p. 163 |
| Limit mode makeup GAIN | **0–36 dB** | p. 163 |
| Compressor GAIN | **≈30 dB** boost (compressor), 36 dB (limiter) | p. 164 |
| Delay scalar offset | 1.1 = 110%; **Trip = 1.333 (133%)**, **Dot = 1.5 (150%)** | p. 166 |
| Delay Q | inverted: **max value = minimum filtering / maximum bandwidth** | p. 166 |
| Distortion count | **13 types**, incl. 2 dual-waveshaper modes | p. 167 |
| X-Shaper DRIVE morph | **0% = waveshaper A, 100% = waveshaper B** | p. 169 |
| X-Shaper graph (sym) | lower-left = **−INF dB** in/out; top-right = **0 dB** in/out | p. 169 |
| X-Shaper (Asym) graph | center = silence (−INF dB); top-right = max positive; lower-left = max negative | p. 169 |
| Filter Clean Mode | **−24 dB pre-gain, +24 dB post-filter** | p. 171 (also p. 142) |
| Filter PAN | default **50% (12 o'clock) = no effect**; CCW: L cutoff ↑ / R ↓; CW: opposite | p. 171 |
| Hyper voices | **1–7**; UNISON 0 = Dimension only | p. 173 |
| Dimension structure | **four delay lines summed out-of-phase**, slowly amplitude-modulated | p. 174 |
| Reverb LO CUT / HI CUT | 0% = no effect; 100% = band fully removed | pp. 175–177 |
| Reverb PLATE DAMP | 0% = no damping; 100% = maximum | p. 175 |
| Reverb PLATE WIDTH | 100% = maximum width | p. 175 |
| Reverb HALL/VINTAGE PRE-DLY, DECAY | **milliseconds** (ranges not stated) | p. 176 |
| Reverb CHORUS (VINTAGE/NITROUS/BASIN) | top value = modulation speed; bottom = pitch depth | pp. 176–177 |
| Scream filter DRIVE | raise **above 50%** to hear the scream | p. 138 |
| Flanges-type filters MIX | set to **50%** for best results | p. 136 |
| EQ GAIN | no effect when band type is High Pass (L) / Lowpass (R) | pp. 169–170 |

Not stated anywhere in the section (do not invent): reverb decay/size/pre-delay numeric ranges; delay time ceilings (ms or note values); EQ frequency/gain ranges; filter cutoff range; Bode shift range in Hz; Phaser POLES values; Hyper RATE units; Utility filter ranges; per-module LEVEL dB limits; max modules per rack.

---

## 4. UNCLEAR Items (consolidated)

1. UNCLEAR: What are the full 13 distortion mode names? Only Tube (default), Downsample, X-Shaper, X-Shaper (Asym) are named in the FX section; no complete list exists elsewhere in the guide (oscillator WARP distortion list pp. 51–54 is a different feature).
2. UNCLEAR: What are the numeric ranges/ceilings for reverb SIZE, DECAY, PRE-DLY, SPIN RATE/DEPTH, ER SIZE, DIFF A/B, DIFFUSION, FEEDBACK, CHORUS? Manual gives units (ms for HALL/VINTAGE PRE-DLY & DECAY) but no ranges.
3. UNCLEAR: What is the maximum delay time (ms ceiling / longest synced note value) for FXDelay? Not stated.
4. UNCLEAR: What are the EQ band frequency ranges, gain dB ranges, and Q ranges? Not stated.
5. UNCLEAR: What are the compressor ATTACK/RELEASE ranges in SINGLE/MULTIBAND (non-Limit) mode, and RELEASE units? Only Limit-mode attack (0–10 ms) is given.
6. UNCLEAR: What are the Phaser POLES allowed values, FREQ units/range, and DEPTH 2 units?
7. UNCLEAR: What are the Hyper RATE units/range and DETUNE range? Is there a BPM sync for Hyper (none listed)?
8. UNCLEAR: Do HYPER and DIMENSION share a single MIX/LEVEL pair or have separate ones? Both control tables list MIX and LEVEL.
9. UNCLEAR: Bode DELAY with BPM off is "measured in Hertz (Hz)" — is this a delay rate rather than a time? What are SHIFT/RANGE/FEED/BALANCE/BLUR numeric ranges?
10. UNCLEAR: Is Convolve ϕ MIN a knob or a toggle, and what is its range? What are SIZE/TONE/ATTACK/DECAY/DAMP/IR GAIN ranges?
11. UNCLEAR: Which VAR-knob spellings are canonical for FXFilter — FX section prints "LP FRO" twice, "COMBFRO", "FRO2"; the filter table (pp. 137–139) prints "COMBFRQ", "FRQ2", and adds "MIX" (Exp MM) not in the FX list.
12. UNCLEAR: Does the FX master Filter keytrack follow oscillator pitch tracking (as described for the synth filter, p. 141) or only the played MIDI note (as described in the FX section, p. 170)?
13. UNCLEAR: Is there any global FX dry/wet, master FX level, or per-bus FX send/return control beyond per-module MIX/LEVEL and MIXER-page bypass buttons? Not described in this section.
14. UNCLEAR: What is the maximum number of FX modules per rack, and can splitters nest inside splitter band racks?
15. UNCLEAR: Where exactly does the Delay filter sit (in the feedback loop vs on the wet output)? Manual only calls it "the delay filter".
16. UNCLEAR: Splitter recombination/summing details and M/S encoding specifics are not described; Splitter L/M/H MIDS panel description contains an apparent typo ("low-end rack").
17. UNCLEAR: Distortion DRIVE exception is printed "With Downsample filter type" — presumably the Downsample distortion mode; wording as printed.
18. UNCLEAR: Does EQUALIZER have a MIX control? None listed (only LEVEL); same for all three splitters.# D — Modulation inventory (Serum 2 User Guide, pp. 183–214)

Source: `/home/zephyradmin/Documents/Serum 2 User Guide.pdf`, extracted via
`pdftotext -f 183 -l 214` → `/tmp/opencode/serum-inv/D.txt`.
Printed page numbers = physical PDF pages. All names below are as printed.
Chapter intro (p. 183): modulation principally involves three areas: 1. Envelopes, 2. LFOs, 3. Modulation Matrix.

---

## 1. Envelopes (pp. 183–187)

### Count and roles
- **Four** modulation sources, labeled **ENV 1, ENV 2, ENV 3, ENV 4** (p. 183).
- **ENV 1 is special**: used with the amplifier, controlling the output volume of each voice; it is **always active** (pp. 185, 186). It can still be assigned to any parameter like the other envelopes (p. 185).
- When ENV 2/3/4 is selected, ENV 1's envelope is faintly visible (gray) in the background (p. 185).

### Stages (ALL that are printed, p. 186)
Knobs: **ATK, HOLD, DEC, SUS, REL** (p. 184).

| Control | Printed description (p. 186) |
|---|---|
| ATK | Attack. The time for the initial run-up from start to peak, beginning with the note on event. |
| HOLD | Hold. The time that the envelope stays at full volume before entering the decay phase. |
| DEC | Decay. The time for the subsequent run-down from the attack level to the designated sustain level. |
| SUS | Sustain. The level during the main sequence of the sound's duration, until the note off event. |
| REL | Release. The time for the level to decay from the sustain level to zero after the note off event occurs. |

- **No DELAY stage is printed anywhere in pp. 183–187.** Printed stage set = AHDSR (attack/hold/decay/sustain/release).
- SUS is a **level**; ATK/HOLD/DEC/REL are **times**.

### Time units / ranges
- Units toggle: **MS or BPM** — values in milliseconds or in subdivisions of a note (p. 185).
- Switching MS → BPM: Serum calculates the **nearest subdivision** to the millisecond value for each control based on host tempo (p. 185).
- Graph verticals (grid): right-click graph → **Grid** sub-menu → **Time** (ms) or **Beats** (p. 185).
- UNCLEAR: no numeric min/max time ranges are printed in this section.

### Curve controls
- **Three** curves, adjustable **directly with the mouse only** (no knobs): **Attack curve, Decay curve, Release curve** (p. 186).
- The manual does NOT print numeric semantics (0/50/100) or exponential-vs-linear laws for the envelope curves in this section.
- Related printed law elsewhere in the chapter: matrix **CRV** — "A 50% value indicates a linear setting" (p. 211); aux CRV — "A setting of 50% designated linear" (p. 212).
- Reconciliation: preset `kParamCurve1/kParamCurve2/kParamCurve3` plausibly map to the three printed curves (attack/decay/release); default-like value `50.0` is consistent with the 50% = linear convention printed for matrix CRV. `66.6` would then be a non-linear curve. UNCLEAR: which direction (>50 = exponential vs logarithmic) is not printed.
- Preset `plainParams` list only `kParamAttack/kParamDecay/kParamRelease` (+3 curves); the manual additionally prints **HOLD** and **SUS** knobs (pp. 184, 186). AGREEMENT on A/D/R + 3 curves; the preset param list appears incomplete relative to the printed knob set (hold/sustain params not in the provided preset facts).

### Looping
- UNCLEAR: no envelope looping is described in pp. 183–187. (Loopback is described only for LFOs in ENVELOPE mode, p. 191.)

### Velocity sensitivity
- UNCLEAR: no envelope velocity-sensitivity control is printed in pp. 183–187. (Velocity is a separate graph mod source, pp. 201–204; matrix menu has "Create Velo->Amp Assignment", p. 214.)

### Trigger / legato behavior (stated laws)
- Main **LEGATO** switch enabled → envelopes do **not** retrigger if a second note is played while a first note is still held (p. 185).
- **Legato Inverted**: right-click envelope graph → context menu → forces that envelope to always trigger at note on, even when legato is enabled (p. 185).

### Display / editing
- Select envelope by tab; edit graph directly with mouse or via knobs (pp. 184, 186).
- **Lock button** (p. 185): Locked = envelope always zooms to perfectly fill the display area (adjusting times changes ruler scaling only); Unlocked = zoom in/out by dragging up/down in the zoom area below the Lock button. Zoom slider also draggable (p. 184).
- Assignment: drag ENV tab onto a knob; pointer shows **+** over valid destinations; release makes the connection (example: ENV 1 → OSC A **WT POS**) (p. 187).
- Right-click an envelope tab → **bypass and remove** destinations assigned to the envelope (p. 187).

---

## 2. LFOs (pp. 188–200)

### Count / visibility
- **Ten** LFOs, each with independent controls (p. 188).
- On patch init, only **LFO 1 to LFO 6** are visible; **LFO 7 to LFO 10** become visible after you use (assign) LFO 6 (p. 188).
- Copy all settings between LFOs: Option-click-drag (macOS) / Alt-click-drag (Windows) an LFO title onto another (p. 189).

### TYPE (p. 191) — complete printed list
- **Normal**
- **Path**
- **Chaos: Lorenz**
- **Chaos: Rossler**
- **S&H**

### MODE (Retrig) (p. 191) — complete printed list
- **FREE** — the LFO follows the host clock and ignores note timing.
- **RETRIG** — retriggers the LFO, causing it to start with a new note; use when the LFO should always have the same timing with new notes.
- **ENVELOPE** — similar to RETRIG, but the LFO plays through a **single cycle before stopping**. A segment can loop in envelope mode via the **loopback point**: Ctrl-click (macOS) / right-click (Windows) a point → **Set Loopback Point Here**; the LFO plays through, then cycles back to the selected loopback point.
- No "Step" mode is printed; step-sequencer behavior is a drawing operation (Shift-click draws steps at grid size, p. 190) and **S&H** is a TYPE.
- Reconciliation: preset `kParamMode` values `"Free"` / `"Envelope"` match printed FREE / ENVELOPE; RETRIG is the third printed mode (expected `"Retrig"`-like value; exact preset string not in provided facts).

### Other controls (pp. 191–193)
| Control | Printed behavior |
|---|---|
| MONO (p. 191) | Monophonic vs polyphonic. Default polyphonic (independent modulation per voice); MONO applies the same modulation to all voices. |
| SHAPE (p. 191) | Pop-up menu to load an LFO preset (overwrites current graph); can save current graph as user-defined preset. |
| DIRECTION (p. 191) | **Forward**, **Reverse**, **Ping Pong**. |
| GRID (p. 192) | Grid size of the graph; double-click horizontal/vertical grid box and type a number. Used for Alt-click snapping and Shift-click step drawing. |
| HOST (pp. 192–193) | With BPM enabled: determines whether playback position "jumps" when rate changes — phase is **anchored to host transport position** (e.g. ¼ → 1 bar may jump to stay fixed to the bar cycle). With BPM disabled (unlike Serum 1): determines whether phase is calculated from the host transport sample position on retrigger; enabled = identical playback each song run; disabled = truly free-running phase continuity across playback starts. |
| BPM/HZ (p. 192) | Snap rate to song-tempo units (**1/4 note, 1/8 note, and so on**) or Hertz (free time). |
| RATE (p. 192) | Playback speed; beat-synced units by default (BPM enabled), or frequency in Hertz (HZ enabled). BPM: right-click RATE → **Swing** (uses the SWING setting above the keyboard). HZ: right-click RATE → **10x** multiplies the Hz range by 10 for faster rates. |
| TRIP/DOT (p. 192) | Set **triplet** and **dotted** time on the rate control respectively; useful to avoid triplet/dotted times when automating rate. |
| RISE (p. 192) | Time for the graph shape to gain influence over the output. LFO begins at a fixed output (value of the **left-most point** of the graph) and slowly becomes the visible shape. |
| DELAY (p. 193) | Time before the rise begins; fixed output during delay. |
| SMOOTH (p. 193) | Smooths LFO output to avoid abrupt jumps without drawing ramps on every segment. |
| PHASE (p. 193) | Sets the start position of the LFO phase. Right-click → **Snap to Grid** snaps phase to vertical grid lines. |

- UNCLEAR: the complete beat-division list is not printed (only "1/4 note, 1/8 note, and so on", p. 192); dotted/triplet exist via TRIP/DOT but no division table.
- UNCLEAR: no numeric Hz range printed (only the 10x range multiplier, p. 192).
- Reconciliation: preset `kParamRate` + `kParamBeatSync` match RATE + BPM/HZ toggle.

### Curve drawing (pp. 189–190)
Tools (each relies on current grid setting, p. 189): **Point** (add/move/delete points, adjust curves between main points), **Flat** (flat lines between points at grid size), **Ramp Up**, **Ramp Down**.

Point operations (p. 190):
- Double-click: add or remove points.
- Shift-click: draw steps at the grid size (step sequencer).
- Option/Alt-click-drag a point: snap to grid size.
- Option/Alt-click-drag any curve point: move **all** curve points at once.
- Click-drag background: select multiple points.
- Cmd/Ctrl-click-drag a point: select multiple points for **relative movement** (rainbow colors; closer points move more, further points move less).
- Ctrl-click (macOS) / right-click (Windows): context menu — set segment shape for Shift-click, remove all selected points, assign start or loopback points.
- Shift-Cmd-click (macOS) / Shift-Ctrl-click (Windows) a point **in Envelope mode**: set as loopback position (or the very last point if no loopback intended).
- UNCLEAR: max point count, named "tension"/"power" parameters, and y-axis orientation (up = max?) are NOT printed in pp. 188–200. Curves exist between main points and are draggable, but no numeric curve law is given.

### LFO Editor (p. 193)
Dedicated larger-canvas editor, same tools, finer adjustments.

### Assignment / depth (pp. 194–196)
- Drag LFO tab to knob (example: LFO 2 → OSC C **DETUNE**); **+** marks valid destinations; destination-count badge appears next to the LFO tab (p. 194); hover shows destination tooltip (e.g. "C Unison Detune") (p. 195).
- Right-click LFO tab → bypass and remove assigned destinations (p. 195).
- Depth shown as **blue halo** around knob; small halo top-left with Up/Down arrow control to drag depth; shortcut Option/Alt-click-drag the main knob (pp. 195–196). Gray halo when that mod source is not selected (p. 196).
- Drag-and-drop default polarity: **centered** knob (e.g. DETUNE) → **bidirectional**; **non-centered** knob (e.g. RES) → **unidirectional** (p. 196). Toggle without the matrix: Shift-Option-click (macOS) / Shift-Alt-click (Windows) the knob (p. 196).
- **Negative depth**: same drag; halo turns **lighter blue**; depth inverted (source up → control influence down) (p. 196). Figure caption "DETUNE Modulator Depth at 100%" (p. 195) — depth expressed in percent.

### Wavetable ↔ LFO shape copy (pp. 197–198)
- Wavetable → LFO: select frame with WT POS, then LFO's **Default** menu → **Wavetable A to LFO** (same for B and C) (p. 197).
- LFO → wavetable: Option-drag (macOS) / Alt-drag (Windows) the LFO tab onto the OSC A/B/C wavetable display (p. 198).

### LFO point modulation buses (pp. 198–200)
- LFO points/curves can themselves be modulated, via **LFO busses**: multiple point modulations by a single source without duplicate assignments (p. 198).
- Menu route: right-click (Ctrl-click macOS) a point → **Modulate X** or **Modulate Y** → select an LFO bus (**initially only LFO Bus 1 appears**) → choose a modulation source. Graph shows a shaded bar for the modulation range (min→max). Multiple points can be selected and configured in a single assignment (p. 199).
- Drag-and-drop route: drag a source (e.g. ENV 2) over a point, drop on the **X** or **Y** button that appears; uses the **next available LFO bus** (p. 200).
- UNCLEAR: total number of LFO buses is not printed.

### Control context menu (pp. 200–201)
**Mod Source** (submenu, all possible sources), **Aux Source** (submenu), **Edit Custom Curve** (curve editor defining a custom mapping applied to the mod source), **Bypass Modulator** (check mark; halo turns gray; also via right-click source tile), **Remove Modulator**, **Remove All Modulators**, **Reset Control** (= Cmd/Ctrl-click), **MIDI Learn** (waits for MIDI CC; CC# assigned to control; saved with preset), **Remove MIDI cc**, **Lock Parameter** (prevents value change when loading presets).

---

## 3. Velocity and Note settings (pp. 201–205)

- MIDI **velocity** and **note** values, customized through a user-defined graph (curve), can modulate **the full range of parameters available in Serum** (p. 201).
- Printed examples: velocity → volume, filter cutoff, brightness of timbre; note → oscillator pitch, filter resonance, effects settings (p. 201).
- **VELO tab** (p. 202): draw the velocity graph; assign by dragging VELO tab to a control (example: FILTER 1 **CUTOFF**, p. 204).
- **NOTE tab** (p. 204): draw the note graph; assign by dragging NOTE tab to a control (example: FILTER 1 **RES**, p. 205).
- Both tabs' context menu: **Legato (Portamento Time)** — portamento applied to the velocity/note curve when a note is triggered while another is held (pp. 202, 204); **Init Graph** — removes all added points, resets graph to a **straight diagonal line** (pp. 202, 204).
- Graph editing operations (p. 203, reused for NOTE per p. 205): double-click add/remove point; drag point to move; drag curve point to create/modify curve between points; Option/Alt-drag a curve point to modify curves between **all** points simultaneously.
- UNCLEAR: no numeric input/output ranges printed (e.g. velocity 0–127 mapping, note range); default graph is a straight diagonal (identity-like), per Init Graph.
- Reconciliation: preset ids 16=Velocity, 17=Note match the VELO/NOTE graph sources.

## 4. Macros (pp. 206–208)

- **Eight** macros (p. 206). Printed label form: **MACRO 1** (p. 207) → MACRO 1–8.
- Purpose: control multiple parameters simultaneously (e.g. cutoff + resonance + pan on one macro) (p. 206).
- Macros are both a **modulation source and a destination**: e.g. set a macro as an aux source, then modulate that macro with another matrix entry (main + aux source) (p. 206).
- Assignment: drag the macro selector onto a control (+ over valid destinations); destination-count badge next to macro; hover tooltip lists destinations (e.g. "A Unison Detune"); same macro can be assigned to multiple controls; modulator depth settable as with other modulators (pp. 207–208).
- Perform via physical controller knob/slider "as you would a mod wheel" (p. 208).
- **Swap**: drag-and-drop a macro onto another macro swaps their assignments (example: MACRO 1 on WT POS ↔ MACRO 2 on PAN) (p. 208).
- Matrix menu: **Apply and Delete Macros** — bakes macro offsets into parameter values, then removes all macro modulation assignments (p. 214).
- UNCLEAR: user renaming of macros is not described in pp. 206–208.
- Reconciliation: ids 25–32 = Macro1–8 (8 macros) — AGREES.

## 5. Oscillators / filters as modulation sources (p. 208, p. 210)

- "You can use the output of **any oscillator or filter** as a modulation source." Drag the module label to a control to create the assignment (p. 208).
- Matrix SOURCE description: **Oscillators** — output of any oscillator (**including NOISE and SUB**); **Filters** — output of **either filter** (p. 210). These are audio-rate sources.
- Reconciliation: ids 49–52 = OscA/B/C/Sub audio, 53/54 = Filter1/2 audio — AGREES with "any oscillator including NOISE and SUB" + "either filter" (2 filters).
- Note: preset id 20 = NoiseOsc is separate from the audio osc ids; the manual does not distinguish a control-rate noise source from the audio NOISE output. UNCLEAR: whether id 20 (NoiseOsc) and the NOISE audio source (within 49–52 per manual wording) are the same or different taps.

## 6. Modulation matrix (pp. 209–214)

### Capacity
- **64 modulation matrix slots** per patch; one destination parameter per slot; **49 different modulation sources** (p. 209).
- Drag-and-drop routing and matrix are integrated: dragging a source to a knob auto-creates the matrix row and vice-versa (p. 209). Access via **MATRIX** tab (p. 210).

### COMPLETE source menu (as printed across the chapter)
Matrix-only sources (cannot be dragged; p. 210–211):
1. **Active Voices** — number of active voices divided by the maximum voices allowed by the **POLY** count setting (p. 210).
2. **Note-On Alt. 1/2** — switches between 0 and 1 at each note-on; **Note-On Alt 2 is the inverse of Note-On Alt 1** (p. 210).
3. **Note-On Rand (Discrete)** — each assigned destination gets a **different** value at note-on (contrast: Note-On Rand 1/2 send the **same** value to every assigned destination) (p. 210).
4. **Note-on Rand 1 and 2** — two separate random numbers generated per note-on event (p. 210).
5. **Oscillators** — output of any oscillator, including **NOISE** and **SUB** (p. 210).
6. **Release Velocity** (p. 210).
7. **Voice Index** — updated at note-on; current index of the Voice panel divided by the number of active steps (p. 210).
8. **Voice Mod 1/2** — updated at note-on; value of the current step in the Voice panel for Mod 1/2 (p. 210).
9. **Expression/MPE X/Y/Z** — Note Expression or MIDI Polyphonic Expression (MPE) axes (p. 210).
10. **Filters** — output of either filter (p. 210).
11. **Mod Wheel** (p. 211).
12. **Aftertouch (channel pressure)** (p. 211).
13. **Poly Aftertouch** (p. 211).
14. **Pitch Bend** (p. 211).
15. **Fixed** — "not really a modulation source"; gives an assignment a fixed value with slider depth control (p. 211).

Draggable sources printed elsewhere in the chapter:
16. **ENV 1–ENV 4** (p. 183).
17. **LFO 1–LFO 10** (p. 188).
18. **VELO** (velocity graph, p. 202).
19. **NOTE** (note graph, p. 204).
20. **MACRO 1–8** (pp. 206–207).
21. Oscillator/filter **module labels** (audio outputs, p. 208; same as items 5/10).

Count reconciliation with preset ids: 1 ModWheel + 4 Env + 10 LFO + Velocity + Note + Aftertouch + PolyAT + NoiseOsc + 2 Rand + 2 Alt + 8 Macro + PitchBend + 3 MPE + ReleaseVelocity + Fixed = **38** (ids 1–38); plus 4 osc audio + 2 filter audio + ActiveVoices + 2 VoiceMod + VoiceIndex + NoteOnRandDiscrete = **11** (ids 49–59). **38 + 11 = 49**, exactly matching the printed "49 different modulation sources" (p. 209).

### Unknown-id resolution
- **ids 13/14/15**: within the stated 6–15 = LFO1–10 block → **LFO 8, LFO 9, LFO 10**. Consistent with the manual: ten LFOs exist; LFO 7–10 are hidden until LFO 6 is assigned (p. 188), which explains why they may be absent from observed presets. NOT chaos/random entries.
- **ids 39–44** (6-id gap between Fixed=38 and OscA audio=49): the manual's 49-source menu reconciles without them, BUT the factory corpus USES them (39:34, 40:32, 41:14, 42:19, 43:2, 44:2 routings; also 47:2, 48:2) — they are real sources beyond the printed menu, NOT reserved/unused. The manual's chaos entries (**Chaos: Lorenz**, **Chaos: Rossler**) are LFO **TYPE** settings (p. 191), not standalone matrix sources; all random/alternate sources already have ids (21/22, 23/24, 59). Probe P-4 (P5) must identify 39–44/47/48 by cycling the plugin's full source menu; until then the converter must preserve these routings flagged, never drop them as reserved.

### Columns / semantics (pp. 211–212)
| Column | Printed behavior |
|---|---|
| SOURCE | Modulation source (e.g. LFO 1); menu includes the matrix-only list above (pp. 210–211). |
| CRV (Curve) | Scales the mod source non-linearly. **50% = linear**. **Gray = bypassed**. Double-click (or right-click → **Editable Curve**) opens a curve editor to define the remapping curve; **RISE** and **FALL** smoothing controls act as a **slew limiter** on the source (p. 211). |
| AMOUNT | Modulation depth via a **bi-directional slider**; left = negative = source output **inverted** before the destination. Cmd-click (macOS) / Ctrl-click (Windows) resets to zero (p. 211). Depth shown in percent elsewhere ("Modulator Depth at 100%", p. 195). |
| POL (Polarity) | **Unidirectional** vs **bi-directional**: destination knob position at the beginning (uni) or the middle (bi) of the modulation range (p. 211). Drag-drop default depends on whether the knob is centered (p. 196). |
| DESTINATION | Pop-up menu selects the parameter modified by the source (p. 211). Macros can also be destinations (p. 206). |
| OUT | Graph showing the shape of the modulation output (p. 211). |
| AUX SOURCE | Secondary source determining the **amount** of modulation; pop-up menu (p. 211). |
| INV | Inverts the aux source signal. Sources are **multiplied** (one scales the other): LFO 1 × ModWheel → inaudible unless wheel raised (default); inverted → no modulation at wheel max, full at wheel min (p. 211). |
| CRV (aux) | Scales the aux source non-linearly; **50% = linear**; gray = bypassed (p. 212). |
| OUTPUT | Scales the **final** modulation output for fine tuning (p. 212). |

### Per-row operations (pp. 212–213)
- **Bypass** button per row (button updates to show bypassed state).
- **Remove** button per row — removes the modulation assignment from the patch.
- Move a row: click-drag the modulation handle to another location (p. 213).
- Expand/collapse matrix: button near top left, or **Option-F (macOS) / Alt-F (Windows)** (p. 212).

### Matrix menu (p. 214)
- **Sort by Source** (ascending by SOURCE column).
- **Sort by Destination** (ascending by DESTINATION column).
- **Lock Matrix (Keep Assignments on Preset Change)** — keeps assignments across preset changes/initialization.
- **Create Vibrato (Unused LFO->Pitch via Wheel)** — maps the next available LFO to **"Main Tuning"** using the Mod Wheel.
- **Create Velo->Amp Assignment** — maps VELO to the Amp.
- **Apply and Delete Macros** — bakes macro offsets into current parameter values, then removes all macro assignments from the matrix.

---

## Preset-file reconciliation summary

| Preset fact | Manual evidence | Status |
|---|---|---|
| Env kParamAttack/Decay/Release | ATK/DEC/REL knobs (pp. 184, 186) | AGREES |
| Env kParamCurve1/2/3 (50.0, 66.6) | 3 mouse-only curves: attack/decay/release (p. 186); 50% = linear printed only for matrix CRV (pp. 211–212) | PARTIAL — mapping plausible; envelope curve numeric law not printed |
| (no hold/sustain/delay in given plainParams) | HOLD and SUS knobs printed (pp. 184, 186); no DELAY printed | CONFLICT/GAP — preset param list incomplete vs printed knobs; delay absent from manual too |
| LFO kParamMode "Free"/"Envelope" | MODE: FREE / RETRIG / ENVELOPE (p. 191) | AGREES (RETRIG third mode) |
| LFO kParamRate, kParamBeatSync | RATE + BPM/HZ (p. 192) | AGREES |
| ids 6–15 = LFO1–10; 13/14/15 "unknown" | Ten LFOs; 7–10 hidden until LFO 6 used (p. 188) | RESOLVED: 13/14/15 = LFO 8/9/10 |
| ids 39–44 unknown | 49 sources total (p. 209) = ids 1–38 + 49–59 exactly | LIKELY RESERVED/UNUSED; chaos = LFO TYPE not source (p. 191). UNCLEAR (no numeric ids printed) |
| id 20 = NoiseOsc vs 49–52 osc audio incl. NOISE | "any oscillator (including NOISE and SUB)" (p. 210) | UNCLEAR: manual doesn't distinguish two noise taps |
| 8 macros, ids 25–32 | eight macros (p. 206) | AGREES |
| 64 slots | 64 slots (p. 209) | AGREES |

## UNCLEAR items (consolidated)
1. UNCLEAR: envelope numeric time ranges (ms min/max, subdivision list) — not printed pp. 183–187.
2. UNCLEAR: envelope curve numeric semantics (0/50/100; which side is exponential) — only matrix CRV states 50% = linear (p. 211).
3. UNCLEAR: envelope looping — not described pp. 183–187.
4. UNCLEAR: envelope velocity sensitivity — not described pp. 183–187.
5. UNCLEAR: envelope DELAY stage — not printed; is it absent in Serum 2 or documented elsewhere?
6. UNCLEAR: complete LFO beat-division list (only "1/4 note, 1/8 note, and so on", p. 192) and numeric Hz range (only 10x multiplier, p. 192).
7. UNCLEAR: LFO max point count, tension/power parameter semantics, y-axis orientation — not printed pp. 188–200.
8. UNCLEAR: total number of LFO point-modulation buses (only "LFO Bus 1" initially, "next available", pp. 199–200).
9. UNCLEAR: velocity/note graph numeric ranges (MIDI 0–127 / note span) — not printed pp. 201–205.
10. UNCLEAR: macro user renaming — not described pp. 206–208.
11. UNCLEAR: source ids 39–44/47/48 — corpus-observed real sources (103+ routings) beyond the manual's 49-menu; manual prints no numeric ids. Probe P-4 identifies them; do NOT treat as reserved.
12. UNCLEAR: id 20 NoiseOsc vs audio NOISE oscillator output — same source or separate taps?
13. UNCLEAR: exact preset string for LFO RETRIG mode (manual prints "RETRIG"; preset facts only show "Free"/"Envelope").
# E — Feature Inventory: Voicing/Portamento, Arpeggiator, Keyboard

Source: `/home/zephyradmin/Documents/Serum 2 User Guide.pdf` (printed page = physical PDF page).
Method: `pdftotext` pp. 215–218 → `E1.txt`, pp. 244–273 → `E2.txt`; plus page renders (215, 217, 218, 246, 248, 249, 250, 251, 253, 262) to read UI values/tables not captured by text extraction.
Scope: "Setting Voicing and Portamento" (215–218), "Using the Arpeggiator" (244–266), "Using the Keyboard" (267–273).
Out of scope: "Using Clips" (219–243) — the CLIP module, a 12-slot piano-roll clip/pattern sequencer (cf. "Working with the Piano Roll", p. 224); noted only for cross-references.

---

## 1. Voicing and Portamento (pp. 215–218)

Panel name: **VOICING** (p. 215). Controls visible in UI: MONO, POLY, LEGATO, voice-count display, ALWAYS, SCALED, PORTA, CURVE (pp. 215, 217).

### 1.1 MONO (p. 216)
- MONO switch enables monophonic mode: only one active note at a time.
- New note while a note plays: earlier note is interrupted — "technically the note is re-pitched to the new pitch" (no new voice).

### 1.2 LEGATO (p. 216)
- Only audible when MONO is enabled.
- When a monophonic voice is interrupted, LEGATO determines whether envelopes/LFOs retrigger.
  - LEGATO on: envelopes do **not** retrigger → smooth change to new note.
  - LEGATO off: envelopes retrigger → each note has same definition.
- LEGATO on with MONO **off**: Serum behaves **paraphonically** (noticeable when ENV 2 modulates a filter); envelope retrigger modes for effects assignments are controlled here too.
- Individual envelopes can be set to behave opposite to LEGATO ("Inverting the Legato Setting", p. 185 — cross-ref only).

### 1.3 POLY (p. 216)
- POLY sets number of simultaneous notes (CPU-limiting use case: fast arpeggio into long release, e.g. 10 s).
- Guidance as printed: "Typically, eight voices is enough and 16 is generally considered a lot."
- POLY control is **disabled when MONO is enabled**.
- UI default shown: POLY = 8, count "0 / 8" (pp. 215, 217).
- **Polyphony Count** display: voices playing / total allowed ("0 / 1" → "1 / 1" when a note plays). Enabling a second oscillator shows "0 / 2": Serum totals active voices in the patch. Single-note voice count **includes unison voices and, for GRANULAR-mode oscillators, grain count** (p. 216).

### 1.4 Limiting polyphony (p. 217)
- Right-click POLY → **Limit Same Note Poly to 1**: re-pressing an already-sounding note (e.g. note 60) does not stack another layer of the same note.
- POLY context menu (figure p. 217): Poly Count (greyed), Limit Same Note Poly to 1, Voice Steal Priority ▸, Reset Control, Lock Parameter.

### 1.5 Voice Steal Priority (p. 217)
When voices exceed POLY, right-click POLY → **Voice Steal Priority** submenu chooses which voices get priority (are **not** stolen). Table as printed (Option = protected class; Description = what gets terminated):

| Option | Description (as printed) |
|---|---|
| Newest | Terminate the earliest played note. |
| Oldest | Terminate the most recently played note. |
| Highest | Terminate the lowest-pitched note. |
| Lowest | Terminate the highest-pitched note. |
| Velocity | Note with the lowest input velocity. |

### 1.6 Portamento (pp. 217–218)
- Glide/pitch bend from one note to another; most useful with MONO enabled (p. 217).
- **PORTA** knob: rate of glide from one note to another (p. 218). No numeric range or unit printed in this section.
- **CURVE**: contour of glide.
  - Convex (typical): pitch departs start quickly, slows near destination.
  - Concave ("dragged down below half"): pitch departs slowly, arrives rapidly. (p. 218)
- **ALWAYS**: on = portamento occurs on a new note even if no note currently playing; off = a note must be held for portamento on the (second) note. (p. 218)
- **SCALED**: portamento rate adjusted by interval distance. One octave apart = PORTA knob time value used; less than an octave = faster; more than an octave = progressively slower. (p. 218)

---

## 2. Arpeggiator (pp. 244–266)

Module: **ARP**, accessed via its button (p. 244). **12 arpeggiators (slots) per arp bank** (pp. 245, 263).
Panes (p. 245): **GLOBAL**, **PATTERN**, **TRANSPOSE**, **PLAYBACK**, **RETRIGGER**, **VELOCITY**.
All pane edits affect only the currently-selected slot unless **EDIT ALL** is enabled (pp. 246, 248).

### 2.1 GLOBAL pane (pp. 246–248)
- **BANK** field + menu: Factory ▸, User ▸, Init, Save Arp Bank… (figures pp. 246, 248; Init p. 247). Loads populates slots + settings.
- **LAUNCH QUANT**: click-drag field; "the interval at which a triggered arp syncs to the clock/DAW". UI default shown: **1/16** (p. 246). Full value list not printed.
- **EDIT ALL** switch: edits apply to all arp slots immediately; off = current slot only. Option (macOS) / Alt (Windows) held while editing applies change to all arps (p. 246).
- Bank init affects only arp bank settings, not oscillators/filters/clips (p. 247). Modified banks show asterisk (*) after name; save dialog allows rename or overwrite (pp. 247–248).

### 2.2 PATTERN pane — shape & rate (p. 248)
- **SHAPE** field (click menu, or < > arrows): "standard up/down patterns as well as less familiar shapes such as **Converge** and **Diverge**, together with a collection of random shapes", plus **Pattern** (custom editor, p. 249). Default slot names: "Up (1/16)", "Down (1/32)" (p. 263). Full SHAPE menu list is NOT enumerated in text or figures.
- **RATE**: unit toggle **BPM** (beats per minute) or **HZ** (Hertz); knob and value field work identically; double-click to type a value. UI shows division value **1/16** (pp. 246, 248); with SHAPE = Pattern the rate field shows **1x** (multiplier) (p. 249 figure).
- **TRIP** button: triplets. **DOT** button: dotted notes. (p. 248)
- Full RATE division list not printed (only 1/16, 1/32, 1x observed).
- Tip: enable LATCH, hold chord, cycle shapes; watch Serum keyboard for visual feedback (p. 248).

### 2.3 Pattern editor (SHAPE = Pattern) (pp. 249–253)
- Pencil button opens editor in top half of interface; left panel = pattern settings, right = arp graph (p. 249).
- Pattern menu: Factory ▸ (e.g. 3 Steps Up, Bender, Calliope, Holden Fill, Init, Mild Salsa — partial list visible in figure), User ▸, Init, Save Pattern…, Rename Pattern… (pp. 249–250, 252). Init affects only current pattern, not bank (p. 250). Modified patterns show (*) (p. 252).

**PATTERN SETTINGS fields (table p. 251; UI defaults p. 250 figure):**

| Field | Semantics (as printed) |
|---|---|
| LENGTH | Pattern length in **bars, beats, and 16th notes** (UI "1. 0. 0"). |
| MODE | Playhead movement: **Normal, Reverse, Pendulum, Random, Rand Start, Rand End, One Shot, Static**. |
| TIME | For random play modes: how often playhead jumps to a new random position; values **between 1/16th note and four bars**. |
| STEP MODE | **Normal, New Only, Chord, Chord (new)**. Chord triggers all held notes each step with voicing determined by step numbers. "New" modes trigger a step only if the input note arrives exactly when the step triggers. |
| WRAP | How pattern steps less than / greater than the number of held keys are treated (UI default "Normal"; full option list not printed). |
| PITCH | Wrap transpose, **0 to 24 semitones** (UI default 12). |
| RANGE | How steps beyond held-key count are transposed (UI default 0). |

**Graph editor (p. 253):**
- Grid size field (default **1/16**) click-drag up/down; scroll via Step area drag or mouse wheel.
- Double-click adds note event (latest shown orange); events carry **step numbers** (figure shows 1, 2, 3) on rows labeled by held-note index (figure rows 6…0, -1, -2); select/drag/copy/cut/paste/move like the CLIP piano roll (cross-ref p. 224).
- **FOLD** row at top of grid (figure).
- **Accent** lane: double-click adds accent to corresponding note event.
- **Strum** lane: double-click adds strumming.
- **Automation lanes** (e.g. **Velocity**, axis 0–200 in figure) with "+" to add lanes; right-click grid elements for context menus.
- Max step count / grid extent not stated.

### 2.4 TRANSPOSE pane (pp. 254–261)
- **SHIFT** knob: transposition per pattern repetition, positive or negative.
- **RANGE** knob: how many times the pattern is transposed by SHIFT.
- Right-click RANGE → **range shape** menu. All examples in guide use SHIFT = 3, RANGE = 4 (p. 254). Full list as printed:

| Shape | Semantics (condensed from pp. 255–261) |
|---|---|
| Up | Transpose by SHIFT, repeat RANGE times. |
| Down | Transpose by SHIFT, repeat RANGE times. |
| Up/Down | Up run (RANGE reps), then immediately reverse direction with same settings. |
| Down/Up | Down run (RANGE reps), then immediately reverse with same settings. |
| Up+Down | Up run (RANGE reps), then start again in reverse direction. |
| Down+Up | Down run (RANGE reps), then start again in reverse direction. |
| Thumb Up | After each transposition, play original arpeggio then another transposition; repeat RANGE times. |
| Thumb UD | Thumb Up, then immediately reverse with same settings. |
| Pinky Up | Transpose to maximum (SHIFT×RANGE); after each transposition play max transposition then original arpeggio transposed; repeat RANGE times. |
| Pinky UD | Pinky Up, then immediately reverse with same settings. |
| Converge | Transpose to maximum; after each transposition, converge transpositions between original and maximum. |
| Diverge | Transpose by SHIFT; after each transposition, diverge further. |
| Con+Diverge | Converge pattern followed by diverge pattern. |
| Chord | Use SHIFT and RANGE to play the chord instead of the arpeggio. |
| Random | Randomly transpose based on SHIFT, RANGE repetitions. |
| Rnd.NoDup | Random transpose without duplicates, SHIFT-based, RANGE reps. |
| Rnd.Drift | Random transpose with bias towards drifting, SHIFT-based, RANGE reps. |
| Rnd.Once | Randomly transpose once (SHIFT-based, RANGE reps), then keep using that pattern. |

- Numeric min/max of SHIFT and RANGE not printed.
- Note: Up/Down vs Up+Down (and Down/Up vs Down+Up, Thumb UD, Pinky UD) descriptions differ only in "immediately reverse" vs "start again in reverse direction" — exact behavioral difference not explained further.

### 2.5 PLAYBACK pane (pp. 261–262)
- **LATCH** button: continue playing without holding keys; highlights when enabled.
- **THRU** button: pass incoming notes to output (like MIDI THRU). Disabled = arpeggiator consumes input; enabled = notes passed through and played.
- Knobs (table p. 262):
  - **OFFSET** — offset the order of the arpeggiator notes.
  - **REPEATS** — number of times the pattern and transpose range are repeated.
  - **GATE** — length of arpeggiator notes, **relative to the RATE setting** (no % range printed).
  - **CHANCE** — probability of a note being played. Right-click → **Pre**: apply CHANCE before the SHAPE pattern advances (guarantees next played note is next in sequence).
- When arp enabled, **MIDI CC64 (sustain)** controls the latch instead of regular note sustain (p. 262).
- Stop arp by releasing keys, stopping a playing clip, or disabling latch (p. 264).

### 2.6 RETRIGGER pane (p. 262)
- **LAUNCH**: retrigger arp when the slot is launched.
- **RATE**: enable + set interval at which the arpeggiator is retriggered (value list/units not printed).
- **NOTE**: retrigger on an incoming note.
- **FIRST**: retrigger only on a first incoming note (e.g. held notes of a chord).

### 2.7 VELOCITY pane (p. 262)
- **VELOCITY** switch: activates velocity-over-time processing (raise or lower output velocities over time).
- **RETRIG**: reset velocity decay value back to incoming velocities whenever RETRIGGER activates.
- **DECAY** knob: speed at which velocities change.
- **TARGET** knob: target velocity toward which DECAY moves.
- No numeric ranges/units printed.

### 2.8 Slots, triggering, MIDI out, module config (pp. 263–266)
- Slot ops (right-click): **Rename Pattern**, **Copy Pattern**, **Paste Pattern**, **Erase Pattern**, **Show Pattern Names**. Copy uses Serum's internal clipboard; cannot copy between Serum instances (p. 263).
- Trigger via slot play button (turns purple when playing) or the **ARP keyboard**: slots arranged like a keyboard; key press launches corresponding arp (key highlights purple); same key relaunches, other key launches that arp (p. 264). Live editing of arp and sound while playing is supported.
- **MIDI OUT** (right-click field, p. 265): **Off** (default, no MIDI to host), **Clip Player** (CLIP player only), **On** (both CLIP player and arpeggiator).
- ARP main context menu (p. 266): **Lock Module** (keep entire ARP module incl. all arps when changing sound presets); **MIDI Input Trigger Octave** (octave from which notes trigger arps, or **Off**; default = lowest octave of the MIDI note range).

### 2.9 Arp-vs-clip relationship (one line)
ARP is a 12-slot real-time chord arpeggiator parallel to the CLIP module's 12-slot piano-roll sequencer: both share the keyboard's KEY/SCALE/TRANSPOSE processing and the MIDI OUT routing (Off / Clip Player / On), and the arp graph editor mirrors the CLIP piano roll (pp. 245, 253, 263, 265, 268).

---

## 3. Keyboard (pp. 267–273)

On-screen keyboard plays notes and hosts MIDI input/output parameters (p. 267). Controls: **TRANSPOSE**, **KEY**, **SCALE**, **SWING**, **OSC MAPPING**.

### 3.1 Transpose (p. 267)
- Range **−24 to +24 semitones** ("two octaves").
- Click-drag field; up/down arrows = ±1 semitone; mouse wheel over field = ±12 semitone increments.

### 3.2 Key and Scale (p. 268)
- KEY and SCALE fields; "very thorough"/"comprehensive" scale list (not enumerated).
- KEY + SCALE + TRANSPOSE apply to **MIDI input and the output of both CLIP and ARP modules**.
- CLIP piano roll feedback: root note highlighted; in-scale notes gray background; out-of-scale darker gray.

### 3.3 Swing (p. 269)
- SWING field: swing applied to "certain notes" for groove/human feel.
- Default **OFF**; moving off OFF reveals a second field = **swing division** (drag/wheel/arrows; division list not printed).
- Display matches host DAW convention: **Ableton Live 12.5%–87.5%**, **FL Studio −150%–150%**; same values in Serum and host should give same swing amount.

### 3.4 Oscillator Mapping (pp. 269–273)
- **OSC MAPPING** button opens Mapping Editor; edits note ranges of **oscillators and arpeggiator** to limit what they respond to. Also via right-click oscillator header → **Edit Note Ranges** (p. 272).
- **KEY** mapping (MAPPING section, lower left): drag range edges to resize; drag range to move; double-click range to type values using the keyboard's note notation; current note/boundaries shown under cursor with keyboard highlight (pp. 270–271).
- **FOLD** checkbox: off = out-of-range notes ignored; on = notes "folded" into the selected range (e.g. sub-bass osc locked to one low octave regardless of played octave) (p. 271).
- **WARP** checkbox: oscillator still warps other oscillators for keys outside its note range (example: OSC A warp = FM from B; check WARP on OSC B to restrict OSC B range without losing the warp) (p. 271).
- Stated uses: splits/layers (bass vs lead), emulate acoustic instrument register timbres, per-range harmonic content (sine low / saw high) (pp. 271–272).
- **VEL** mapping: edit velocity ranges of oscillators and arpeggiator; drag edges/move range; complete velocity range **1 to 127** (pp. 272–273).

---

## 4. Stated numeric laws / units

| Item | Value / law | Page |
|---|---|---|
| Keyboard TRANSPOSE | −24…+24 semitones; arrows ±1; wheel ±12 | 267 |
| Wrap PITCH (pattern editor) | 0…24 semitones | 251 |
| Pattern TIME (random modes) | 1/16th note … 4 bars | 251 |
| Pattern LENGTH | bars . beats . 16th notes | 251 |
| Velocity mapping range | 1…127 | 273 |
| Swing display (host-dependent) | Ableton Live 12.5%…87.5%; FL Studio −150%…150% | 269 |
| POLY default (UI) / guidance | 8 (UI); "eight voices is enough and 16 … a lot" | 215–216 |
| Voice count | includes unison voices + granular grain count | 216 |
| SCALED portamento | 1 octave = PORTA time; < octave faster; > octave progressively slower | 218 |
| CURVE | below half = concave | 218 |
| Arp slots per bank | 12 | 245, 263 |
| LAUNCH QUANT default (UI) | 1/16 | 246 |
| RATE default (UI) | 1/16 (BPM/HZ units); 1x when SHAPE=Pattern | 246, 248–249 |
| Transpose examples | SHIFT=3, RANGE=4 | 254 |
| GATE | relative to RATE (no absolute units) | 262 |
| CC64 | controls LATCH when arp enabled | 262 |
| MIDI Input Trigger Octave default | lowest octave of MIDI note range, or Off | 266 |
| Graph editor (UI observations) | grid 1/16; step rows 6…−2; Velocity lane axis 0–200 | 253 |

---

## 5. UNCLEAR items

- UNCLEAR: What are the exact min/max values of the POLY setting? (Only default 8 and 8/16 guidance printed, pp. 215–216.)
- UNCLEAR: What are the PORTA knob's time range and units (ms/s)? Not stated anywhere in pp. 215–218.
- UNCLEAR: What is the complete SHAPE menu list (note-order directions)? Text names only up/down patterns, Converge, Diverge, "random shapes", Pattern; slot names show Up, Down (pp. 248, 263). No expanded menu figure.
- UNCLEAR: What is the complete RATE division list (1/4…1/64 etc.)? Only 1/16, 1/32, and 1x observed (pp. 246, 248–249, 263); TRIP/DOT interaction with divisions not quantified.
- UNCLEAR: What are the numeric ranges of TRANSPOSE SHIFT and RANGE knobs? (Only example SHIFT=3/RANGE=4, p. 254.)
- UNCLEAR: What is the exact behavioral difference between "Up/Down" and "Up+Down" (and Down/Up vs Down+Up)? Descriptions differ only in "immediately reverse" vs "start again in the reverse direction" (pp. 255–256).
- UNCLEAR: What are the LAUNCH QUANT selectable values? (Default 1/16 shown; list not printed, p. 246.)
- UNCLEAR: What are the RETRIGGER RATE values/units? (p. 262.)
- UNCLEAR: What are the numeric ranges of GATE (%?), CHANCE, OFFSET, REPEATS, DECAY, TARGET? (pp. 261–262.)
- UNCLEAR: What is the full WRAP option list? (UI shows "Normal" only, pp. 250–251.)
- UNCLEAR: What is the maximum pattern step count / graph extent? (Figure shows rows 6…−2 and ~4 bars; not stated, p. 253.)
- UNCLEAR: What does the arp graph FOLD row do? (Visible in figures pp. 249, 253; no text description in scope.)
- UNCLEAR: Does keyboard SWING affect ARP/CLIP output? Only KEY/SCALE/TRANSPOSE are explicitly stated to apply to CLIP/ARP output (p. 268); swing described only as "applied to certain notes" (p. 269).
- UNCLEAR: What are the swing division options and the full KEY/SCALE lists? (Not enumerated, pp. 268–269.)
- UNCLEAR: Which specific octave is "MIDI Input Trigger Octave" default (note number)? Described only as "lowest octave of the MIDI note range" (p. 266).
- UNCLEAR: How does arp THRU interact with LATCH/CC64 and with velocity/key mapping? Not stated (pp. 261–262).
# F — Sample-Based Engines: Serum 2 User Guide Feature Inventory (pp. 58–122)

Source: `/home/zephyradmin/Documents/Serum 2 User Guide.pdf`, extracted via
`pdftotext -f 58 -l 122` → `/tmp/opencode/serum-inv/F.txt`. Printed page numbers equal
physical PDF pages (verified against printed footers). Warp-mode cross-reference extracted
separately from pp. 49–57 (`F-warp.txt`) because all four engine sections point to
"Exploring the Warp Modes" on page 49.

Conventions: control names are exactly as printed (case preserved). Values/units are given
only where the guide prints them; anything not printed is marked UNCLEAR. Image-only UI
(menu screenshots, settings panes) whose contents are not transcribed in the text is flagged.

---

## 1. Multisample Instrument (pp. 58–67)

### 1.1 Concept and selection (pp. 58–59)
- Any of OSC A / OSC B / OSC C can be set to **Multisample** via the oscillator header menu (p. 58).
- A multisample instrument = array of samples (recordings of a real instrument) across pitches,
  intensities (velocities), and articulations (plucking, bowing, mallets). Serum selects the sample
  by evaluating **both pitch and velocity** of the MIDI note (p. 58).
- Instrument chosen from a drop-down menu of presets, or loaded via **Load SFZ** (p. 59).
- **SFZ** (p. 59): text-based files describing how audio samples (e.g. WAV) should be played by a
  sampler; map samples to specific notes, velocities, or other MIDI parameters; can include
  instructions for **dynamic layers, key switches, round robins**, and other articulations.
  Serum supports **SFZ envelope parameters**.
- **SoundFont 2 (SF2) is NOT natively supported**; guide suggests open-source SF2→SFZ converters (p. 59).
- Waveform display is empty until an instrument is loaded (p. 59).

### 1.2 Display / zone–key–velocity mapping as described (pp. 60, 63)
- After loading, the display shows the multisamples comprising the instrument; **playing a note
  highlights the specific sample representing the corresponding pitch and velocity** (p. 60).
- Clicking in the display shows the waveform of the **last note played** (p. 60).
- Zone mapping is only described indirectly: TIMBRE "for multisamples with zone mapping … inversely
  adjusts mapped samples to pitch … across different key zones" (p. 63). There is **no zone editor,
  key-range/velocity-range table, or crossfade-between-zones description** in this section; mapping
  semantics come from the SFZ file itself (p. 59).
- UNCLEAR: Does Serum expose/edit SFZ key/velocity zones, group crossfades, or round-robin state in the UI, or only honor them from the file? Not described.

### 1.3 Envelope (pp. 61–62)
- Envelope pane opened via a button (icon not named in text); **initially disabled** (p. 61).
- SFZ files contain envelope info for playback: **per note, per group, or global** (p. 61).
- **OVERRIDE** button activates the envelope display and overrides the SFZ envelope configuration (p. 61).
- Knobs (table pp. 61–62):
  - **DELAY** — time **in milliseconds** before the envelope begins after note trigger (pause before
    attack). Right-click → **BPM Sync** context option; when selected, delay is set **in beats and bars** (p. 61).
  - **A (Attack)** — time to reach maximum level after trigger (p. 61).
  - **H (Hold)** — time at peak level after attack, before decay (p. 61).
  - **D (Decay)** — time from max level to sustain level (p. 61).
  - **S (Sustain)** — steady **level** held while note is held; lasts indefinitely until release (p. 62).
  - **R (Release)** — time to fade out after note release (p. 62).
- Envelope also editable by dragging points on the graph; cursor indicates horizontal-only vs free
  movement (p. 62).
- UNCLEAR: Units/ranges of A, H, D, R (only DELAY is explicitly ms; S is a level, unit not printed). No numeric ranges printed for any stage.

### 1.4 Velocity Track and Random (p. 62)
- **VEL TRACK** — adjusts sensitivity to note velocity; "After enabling velocity tracking, click and
  drag in the field to modify the setting." (p. 62).
- **RAND** — randomizes the **initial phase of the sample**; "similar to the random setting for other
  oscillator modes"; click-drag in field (p. 62).
- UNCLEAR: Numeric range/units of VEL TRACK and RAND (percent? 0–100?) not printed; how VEL TRACK is "enabled" (toggle vs value) not specified.

### 1.5 TIMBRE (p. 63)
- **TIMBRE** knob adjusts multisample timbre. For zone-mapped multisamples it **inversely adjusts
  mapped samples to pitch**: normally higher notes → higher-pitched samples; with inverse adjustment,
  higher notes trigger samples mapped to lower pitches and vice versa (experimental timbral effect) (p. 63).
- UNCLEAR: Range/units of TIMBRE; behavior for instruments without zone mapping not described.

### 1.6 UNISON (pp. 63–66)
- **UNISON** field: number of unison voices ("stacking"); click-drag or double-click to type (p. 63).
- CPU warning: field **color changes** as voice count increases (p. 63).
- Settings pane (button; table pp. 64–65):
  - **MODE** — detune mode: **Linear** (even frequency spacing), **Super** (dense, slight stereo
    spread, supersaw), **Exp** (exponentially wider spacing away from center), **Inv** (lower voices
    detuned more sharply), **Random** (unpredictable per-voice detune) (p. 64).
  - **STACK** — "Set the unison stacking." (no further detail printed) (p. 64).
  - **WIDTH** — stereo spread of unison voices (p. 65).
  - **RANGE** — extent of detuning around the central frequency (p. 65).
  - **WARP 1** — spread warp amount per voice around current WARP 1 knob position (p. 65).
  - **WARP 2** — spread warp amount per voice around current WARP 2 knob position (p. 65).
- **DETUNE** knob — tuning offset **+/-** for additional voices; only applicable when unison > 1 (p. 66).
- **BLEND** knob — level offset of unison voices vs "central" voice(s) (1 if odd count, 2 if even);
  wet/dry mix between unison (wet) and non-unison (dry); **default 75% = even blend**; only applicable
  when unison voices > 2 (p. 66).
- Note: Multisample unison pane has **no START/SPAN** entries (unlike Sample/Granular/Spectral).
- UNCLEAR: Max unison voice count; units of DETUNE (cents? semitones?), RANGE, WIDTH, STACK options — none printed.

### 1.7 Warp (p. 66)
- Default **OFF** (displayed next to knob); click setting → menu of warp modes; **< >** arrows cycle
  modes; knob sets **depth**. Text says "manipulate the playback/sound of the wavetable oscillator"
  (verbatim; apparently boilerplate). Refers to "Exploring the Warp Modes", p. 49 (p. 66).
- UNCLEAR: Which subset of the p. 49 warp-mode list is offered in Multisample mode (see §5).

### 1.8 PAN / LEVEL (p. 66)
- **PAN** — placement of the waveform in the stereo field (left to right).
- **LEVEL** — output volume of the oscillator.
- No units/ranges printed.

### 1.9 Switching out of Multisample (p. 67)
- Multisample menu → **Switch to Single Sample**: oscillator switches to **Sample mode** with the
  **last-played note** loaded as the sample (p. 67).
- Then Sample menu → **Switch to Wavetable** (hover) → import-options menu (same options as other
  wavetable-import areas; detailed on p. 291, outside this inventory) → Wavetable mode (p. 67).

---

## 2. Sampler — Sample Instruments (pp. 68–84)

### 2.1 Concept, tuning, root note (p. 68)
- Versatile sampler; slicing tools integrated with **CLIP mode**; samples convertible to wavetables (p. 68).
- **Default tuning: all samples assumed tuned to C3**, "following the standard that MIDI Note 69 is
  A3 at 440 Hz" (p. 68).
- Root note override via **note name at end of file name**, e.g. `Morning Bass F2.flac` → root F2;
  flats/sharps equivalent (`Eb3` = `D#3`). **Separator must be a space or underscore** — no other
  separators supported (p. 68).
- Serum also reads **pitch data embedded in the instrument chunk of a WAV file** (p. 68).

### 2.2 Selection and loading (pp. 69–70)
- OSC A/B/C header → **Sample** (p. 69). If a sample was already chosen in **Granular or Spectral**
  mode, it appears in the display; otherwise empty (p. 69).
- Drop-down: factory presets (**tonal and non-tonal**), **Serum wavetables loadable as samples**,
  **Load Sample** file dialog; menu can also show file location / **Reload Sample** (p. 70).

### 2.3 Start / End (p. 71)
- Hover over sample → drag left/right **start and end markers** directly (p. 71).
- No numeric fields/units for start/end described in this section (loop points have LS/LE fields, §2.7).

### 2.4 Sample operations (right-click context menu) (pp. 71–73)
All operations also available in Granular and Spectral modes (p. 71). Table pp. 72–73:
- **Show Marker Animation** — start/end/loop-start/loop-end markers animate to show assigned
  modulation; **dragging markers disallowed while enabled** (p. 72).
- **Zoom to Start and End** — toggle; resets zoom to show both markers; when enabled, mouse
  zoom/pan disabled; when disabled (default), click-drag up/down = zoom, left/right = pan (p. 72).
- **Snap Off** — free placement of start/end/loop points (p. 72).
- **Snap to Zero** — snap to nearest zero-crossing (prevents clicks/pops) (p. 72).
- **Snap to Beats** — align to nearest beat grid of track tempo (p. 72).
- **Snap to Loop** — start/end snap to nearest pre-defined loop points in the waveform (p. 73).
- **Fade Edges** — fade-in/out at sample start/end; settings **1ms to 128ms, plus None** (p. 73).
- **Normalize** — maximize peak loudness without distortion (p. 73).
- **Reverse** — reverse the audio (p. 73).
- **Trim** — trim to current start/end markers (p. 73).
- **Slicing Off / Slice Auto / Slice Manual** — see §2.5 (p. 73).
- **Non-destructive** to original file: Fade Edges, Normalize, Reverse, Trim; undo/redo buttons;
  **Reload Sample** clears all operations (p. 73).

### 2.5 Slicing (pp. 74–76)
- Three options: **Slicing Off**, **Slice Auto** (user-configurable threshold/sensitivity),
  **Slice Manual** (auto-slice then manual adjust). Process identical in Sample, Granular, Spectral (p. 74).
- Auto: **yellow horizontal threshold line**; drag **down = lower threshold = more slices**,
  up = fewer. Hovering a slice shows its **assigned note** (example: A1) (p. 74).
- Zoom: click-drag up/down or mouse wheel; pan left/right when zoomed (p. 75).
- Manual: drag slice handles; **Option-click (macOS) / Alt-click (Windows)** adds a slice, or removes
  it when over an existing slice; click-drag zoom disabled in manual mode (p. 75).
- Extra options when slicing enabled (p. 76):
  - **Play Slice to End** — toggle; play from triggered slice to sample end; otherwise playback stops
    at next slice marker.
  - **Play Single Slice** — toggle; any note plays just one slice; **playback rate scales with trigger
    note** (higher = faster); mod source assignable to the **"single slice"** destination to choose
    the slice; combinable with Play Slice to End.
  - **Root Note** — note that plays the first slice; **any C note from C-1 to C8**.
  - **Send to Selected Clip (x)** — send slices to currently selected clip (default **Clip 1**) in the
    CLIP module, each slice on its corresponding trigger note (example: root C3 → successive notes).
  - **Auto-Sync to Clip** — same, but clip auto-updates when slices change (threshold edits).

### 2.6 Loop menu — one-shot vs loop behavior (pp. 77–78)
Loop menu options also available in Granular and Spectral (p. 77). Options as printed (pp. 77–78):
- **One-shot** — "The sample plays forward for the duration of the note." Used for drums/percussion/FX
  where full sample duration matters (p. 77).
- **Fwd Loop** — plays start marker → loop end marker, then loops back to loop start; onset then
  sustain (p. 77).
- **Rev Loop** — plays start → loop end, then **reverses direction** back to loop start, then loops
  backwards to loop end (reverse-repeat effect) (p. 78).
- **Fwd/Rwd Loop** — forward/reverse (ping-pong) loop for note duration; plays from start marker
  **uninterrupted until reaching the loop** (p. 78).
- **Tailed** — plays forward **from halfway through the sample** to the end (tail), then loops the
  tail **as the amplitude decays** (natural fade-out) (p. 78).
- **Relative Loop** — looped section moves **relative to the playback start position** (useful when
  modulating start) (p. 78).
- **Link Loop Length** — loop end moves with loop start, **keeping loop length constant** (p. 78).
- **Exit Loop on Release** — on key release, when amp envelope enters release phase, playback exits
  the loop and plays to sample end (p. 78).
- UNCLEAR: Are Relative Loop / Link Loop Length / Exit Loop on Release independent toggles or
  exclusive loop modes? Printed in the same options table without clarification.
- UNCLEAR: One-shot behavior after note release (does playback continue to sample end?) not stated
  beyond "for the duration of the note".

### 2.7 Loop start / end (p. 79)
- Set by dragging **blue markers** (hover top of display; drag between them moves both) or via
  **LS** (loop start) / **LE** (loop end) fields: click-drag, or double-click to type a value (p. 79).
- Markers movable **while note is looping** (p. 79).
- Default modifier (**Cmd/Ctrl-click or double-click, depending on GLOBAL setting**) between markers
  resets loop points to playback start/end positions (p. 79).
- Cannot drag loop markers outside playback start/end markers; but drag/automate/modulate can put
  **LE before LS → loop direction reversed** (p. 79).
- UNCLEAR: Units of LS/LE fields (samples? percent? time?) not printed.

### 2.8 Crossfade (p. 79)
- Crossfade on the sample loop blends overlapping regions at loop boundaries to avoid clicks/pops/
  tonal mismatch. Click the (unnamed icon) button and **drag up** to set amount; **light blue curve**
  shows it graphically (p. 79).
- UNCLEAR: Crossfade units/range (ms? %) not printed.

### 2.9 SCAN (p. 80)
- **SCAN** knob sets **speed and direction of sample playback** (p. 80).
- Scan context menu (p. 80):
  - **Range** — **+/- 200% (default), +/- 400%, +/- 800%**.
  - **Reverse** — reverse scan direction; automatable/modulatable.
  - **Lock Scan Rate (to Tempo)** — scan rate changes with tempo.
  - **Sample Length to BPM** — sample length set from host DAW BPM; **SCAN knob becomes RATE**,
    set in **beats and bars**.
- Note: **Key Track is NOT listed in the Sample scan menu** (it is listed for Granular p. 100 and
  Spectral p. 116).
- UNCLEAR: What 100% scan means physically (original speed?) not defined in this section.

### 2.10 UNISON (pp. 81–83)
- Same UNISON field/CPU-color behavior as Multisample (p. 81).
- Settings pane (pp. 81–83): **MODE** (Linear, Super, Exp, Inv, Random — same descriptions),
  **STACK**, **WIDTH**, **RANGE**, plus:
  - **START** — **random offset** to each voice's starting position (timing differences) (p. 83).
  - **SPAN** — **fixed offset** to each voice's starting position (p. 83).
  - **WARP 1 / WARP 2** — per-voice warp spread around respective knob positions (p. 83).
- **DETUNE** knob (+/- tuning offset, unison > 1 only) and **BLEND** knob (default **75%**, voices > 2
  only) described as separate knobs, same semantics as Multisample (p. 83).
- UNCLEAR: voice-count max, DETUNE/RANGE/WIDTH units, STACK options — not printed.

### 2.11 Warp (p. 83)
- Identical text to Multisample: default **OFF**, menu + **< >** arrows, knob = depth, reference to
  "Exploring the Warp Modes" p. 49 (p. 83).

### 2.12 PAN / LEVEL (p. 84)
- **PAN** — stereo placement (left to right); **LEVEL** — oscillator output volume (p. 84).

### 2.13 Switch to Wavetable (p. 84)
- Sample menu → hover **Switch to Wavetable** → import options menu (same as other import areas;
  details p. 291) → oscillator becomes Wavetable mode with converted wavetable (p. 84).
- Note: Sample section describes **no TIMBRE knob** (Timbre appears only for Multisample in these pages).

---

## 3. Granular Synthesis (pp. 85–103)

### 3.1 Concept and selection (pp. 85–87)
- Granular = break sample into **grains** (tiny segments, "typically … a few milliseconds"),
  recombine; each grain individually controllable in **pitch, shape, duration, playback speed**;
  real-time time-stretch / pitch-without-duration change (p. 85).
- **CPU-intensive** vs Wavetable/Sample/Multisample (p. 85).
- OSC A/B/C header → **Granular** (p. 85). Sample already chosen in **Sample or Spectral** mode
  carries over (p. 86). Presets (tonal/non-tonal), Serum wavetables as samples, **Load Sample**,
  show location / reload (p. 86).
- Start/end markers: same drag interaction as Sample (p. 87).
- Right-click operations: "**Most** of the operations available in Granular mode are also available
  in Sample mode" → see Sample operations p. 71 (p. 88). (Which ones differ is not enumerated.)

### 3.2 Loop menu extras: Loop Grains and Manual (p. 89)
- Loop menu: most options shared with Sample (p. 77 reference) (p. 89).
- **Loop Grains** — "sets the grain playback to respect loop markers" (p. 89).
- **Manual** mode — playhead replaced by a **red X|Y dot**; **SCAN knob controls the horizontal
  position of the dot**; on note play the sample **does not scan**; position (or the Y-assigned
  parameter) freely automatable/modulatable by dragging mod sources onto the dot;
  **slicing unavailable in Manual** (p. 89).

### 3.3 Loop start/end and crossfade (p. 90)
- LS/LE fields + blue markers: identical semantics to Sample §2.7, incl. reset modifier, no dragging
  outside playback markers, LE-before-LS reverses loop (p. 90).
- **Crossfade applies to individual grain playback**; button + drag up; light blue curve;
  **requires Loop Grains enabled** in loop menu to take effect (p. 90).

### 3.4 Window Amount (grain amplitude window) (pp. 91–93)
- Button opens **grain amplitude window settings**; **Option-click (macOS) / Alt-click (Windows) +
  drag the button** quickly changes **window amount and skew** without opening settings (p. 91).
- Settings (p. 91):
  - **AMOUNT** — influence of the window curve; **per-grain randomization field** for amount;
    click-drag or double-click to type.
  - **SKEW** — window skew; **per-grain randomization field** for skew; same input methods.
  - **SHAPE** — grain window shape; preview shown on left. Shape determines per-grain volume
    evolution (attack/decay character).
- Shapes (pp. 91–93), exact names:
  - **Hann** — smooth symmetrical cosine fade-in/out (p. 91).
  - **Welch** — smooth parabolic curve, strong central emphasis (p. 92).
  - **Gaussian** — bell curve, symmetric peak (p. 92).
  - **Blackman-Harris** — steep slopes, smooth central peak, strong edge attenuation, minimized
    spectral leakage (p. 92).
  - **Sinc** — oscillating pattern fading out, sharp center, oscillating tails (p. 92).
  - **Tukey** — rectangular + tapered hybrid: flat center, tapered edges (p. 92).
  - **Triangle** — linear rise to peak, symmetric linear decay (p. 92).
  - **Trapezoid** — linear rise, flat sustain, linear decay (p. 92).
  - **ExpDec** — exponential decay from full volume; sharp attack (p. 92).
  - **Exp Dec Rev** — reversed exponential decay: low → full volume, swelling attack (p. 93).
    (Name spacing inconsistent in print: "ExpDec" vs "Exp Dec Rev".)
- UNCLEAR: Numeric ranges/units for AMOUNT, SKEW, and their randomization fields; SKEW semantics
  (asymmetry direction?) beyond "window skew" not defined.

### 3.5 UNISON (pp. 93–95)
- UNISON field stacks **granular oscillators**; same CPU-color warning (p. 93).
- Settings pane (pp. 94–95): **MODE** (Linear, Super, Exp, Inv, Random), **STACK**,
  **DETUNE** (tuning offset for additional voices), **BLEND** (level offset vs central voice(s);
  wet/dry; **default 75%**; only when voices > 2), **WIDTH**, **RANGE**, **START** (random start
  offset per voice), **SPAN** (fixed start offset per voice), and granular-specific:
  - **SPAWN PATTERN** — timing offset at which unison grain voices are spawned (p. 95):
    - **Together (default)** — all unison grain voices spawn simultaneously.
    - **Even** — spawn timing spread evenly over the period before next spawn.
    - **Exp** — timing between voices increases over that period.
    - **Random** — randomly distributed over that period.
- Note: DETUNE/BLEND appear **inside** the granular settings table (vs separate knobs in
  Multisample/Sample); **no WARP 1/WARP 2 spread rows** in granular unison table (per-grain
  Rand Warp / Rand Warp 2 exist instead, §3.8).
- UNCLEAR: max voices; units of DETUNE/RANGE/WIDTH/START/SPAN; STACK options.

### 3.6 X|Y control (pp. 96–98)
- Enable **X|Y Control** via context menu → **red dot** in display; new context-menu entry selects
  the **Y axis parameter** (p. 96).
- Y axis options (table p. 97), exact names:
  - **None** — no Y target.
  - **Level** — oscillator level.
  - **Warp** — "The WARP 1 setting."
  - **Warp 2** — "The WARP B setting." (printed naming inconsistency: WARP 2 ↔ WARP B)
  - **Density** — density of the grain cloud.
  - **Grain Length** — duration of each grain.
  - **Window Amt** — window amount (influence of window curve).
  - **Window Skew** — window skew.
  - **Rand Offset** — per-grain offset randomization.
  - **Rand Dir** — per-grain direction randomization.
  - **Rand Pitch** — per-grain pitch randomization.
  - **Rand Length** — per-grain length randomization.
  - **Rand Pan** — per-grain pan randomization.
  - **Rand Gain** — per-grain level randomization.
  - **Rand Window** — window amount randomization.
  - **Rand Skew** — window skew randomization.
  - **Rand Warp** — "The WARP A randomization."
  - **Rand Warp 2** — "The WARP B randomization."
- After choosing a Y parameter (≠ None), an additional menu chooses **how to modulate the Y axis
  parameter** ("Y Axis Modulation Menu", p. 98) — options are screenshot-only.
- UNCLEAR: Y Axis Modulation Menu option list not transcribed in text (p. 98 image).
- UNCLEAR: X axis semantics beyond Manual-mode horizontal position (does X always = scan position
  when not in Manual?) not explicitly stated.
- UNCLEAR: Where Rand Window / Rand Skew / Rand Warp / Rand Warp 2 knobs live in the UI (window
  pane has amount/skew randomization fields; warp pane is image-only, p. 99).

### 3.7 Warp mode, SCAN, DENS, LENGTH, PAN, LEVEL (pp. 98–102)
- Parameter row overview: scan rate, density, length, warp mode, pan, level (p. 98).
- **Warp Mode** (p. 99): button shows/hides **warp settings** pane (contents image-only); default
  **OFF**; click setting → mode menu; **< >** arrows; knob = depth; reference p. 49.
  - UNCLEAR: Granular warp-settings pane contents (e.g., per-grain warp randomization knobs,
    warp-per-grain vs warp-per-voice semantics) not transcribed.
- **SCAN** (pp. 99–100): sets **scan rate** = how quickly the playhead moves through the sample to
  generate grains; **grain playback start position = current playhead position**. Higher rate →
  grain starts spread further apart → less overlap; lower → stretched/drone-like; **negative →
  playhead reverses; 0 → playhead stops** (p. 99).
  - Scan menu (p. 100): **Range** — **+/- 200% (default), "+/400%" (as printed; presumably
    +/- 400%), +/- 800%**; **Reverse** (automatable/modulatable); **Key Track** — disabled: scan
    rate fixed regardless of key; enabled: scan rate proportional to note pitch (higher notes →
    faster scan); **Lock Scan Rate (to Tempo)**; **Sample Length to BPM** → SCAN becomes **RATE**
    in beats and bars.
- **DENS (Density)** (p. 101): density of grain cloud = **rate at which grains are spawned**;
  right-click knob → three modes:
  - **Free** — spawn rate in **Hz**.
  - **BPM Sync** — spawn at **bar/beat division of host tempo**; context menu adds **Triplet** and
    **Dotted** options (whether such divisions are selectable with the knob).
  - **Grains** — spawn rate computed from grain length so a **consistent number of grains is
    playing at any time** (number set by the control).
  - Additional context options:
    - **Jump Start** — enabled: multiple grains spawn at note start so **full density immediately**;
      disabled: single spawn at note start, density builds over subsequent spawns (softer start).
    - **Max Grains** — cap on simultaneous grains **including unison grain voices**; at cap, spawn
      attempts **skip and wait** until a grain stops (CPU protection).
- **LENGTH** (pp. 101–102): duration of each grain; shorter = sharper/rhythmic, longer = smoother/
  sustained. Right-click knob → three modes (p. 102):
  - **Free** — "Gain length can be set in **seconds or milliseconds**" (printed typo for "Grain").
  - **BPM Sync** — bar/beat division of host tempo; **Triplet** / **Dotted** sub-options.
  - **Percent** — grain length as **percent of the density period**; **not available when DENSITY
    mode = Grains**.
- **PAN** (p. 102) — stereo placement of the sample (left to right).
- **LEVEL** (p. 102) — oscillator output volume.
- UNCLEAR: numeric ranges for SCAN %, DENS (Hz range, max grain count), LENGTH (s/ms range, %
  range), Max Grains limit values — none printed.

### 3.8 Grain randomization (pp. 102–103)
- Lower row of knobs (table p. 102), exact names:
  - **OFFSET** — per-grain randomization of the offset.
  - **DIR** — per-grain randomization of the direction.
  - **PITCH** — per-grain pitch randomization.
  - **RAND (LENGTH)** — per-grain length randomization.
  - **RAND (PAN)** — per-grain pan randomization.
  - **RAND (LEVEL)** — per-grain level randomization.
- **Reverse Grains** (p. 103): right-click **DIR** knob → **Reverse Grains** toggle; reverses grains
  as part of per-grain direction randomization; **automatable/modulatable** to switch playback
  direction of **all grains at once**.
- Randomized dimensions total (knobs + window/warp fields + Y-target list): offset, direction,
  pitch, length, pan, level/gain, window amount, window skew, warp 1 (A), warp 2 (B).
- UNCLEAR: ranges/units of all randomization knobs (percent? semitones for PITCH? ms for LENGTH?)
  not printed; whether RAND (LEVEL) and Y-target "Rand Gain" are the same parameter (names differ).

### 3.9 Switch to Wavetable (p. 103)
- Granular menu → hover **Switch to Wavetable** → import options (p. 291 reference) → Wavetable mode.

---

## 4. Spectral Synthesis (pp. 104–122)

### 4.1 How the engine is described (p. 104)
- "Generates sound by **analyzing and manipulating the frequency spectrum** of a sound, breaking it
  down into its **individual frequency components or partials**"; focuses on **harmonic and
  inharmonic content**; alter frequency bands, add/remove harmonics, shift spectral content over
  time; dynamic filtering and precise spectral editing (p. 104).
- **FFT is explicitly referenced** in the scan options (p. 117): **Phase Lock** "adjust the **FFT
  phases** to minimize the audible phase change between **FFT blocks**"; **Transients** "preserves
  transients that would otherwise be smeared by **FFT processing**". So: FFT-block-based
  analysis/resynthesis of the sample spectrum is the described model; the guide never uses the
  phrase "FFT resynthesis" nor gives FFT size/overlap/hop parameters.
- CPU-intensive (p. 104).
- UNCLEAR: FFT size, hop/overlap, resynthesis algorithm details — not documented in these pages.

### 4.2 Selection, display, start/end (pp. 104–106)
- OSC A/B/C header → **Spectral** (p. 104). Sample chosen in **Sample or Granular** carries over (p. 105).
- Presets (tonal/non-tonal), wavetables as samples, **Load Sample**, location/reload (p. 105).
- Loading shows the **spectral representation**; **click-drag up/down in the frequency spectrum to
  zoom**; fully zoomed out = both start and end markers visible (p. 106).
- Start/end markers: same drag interaction (p. 106).

### 4.3 Sample High / Low frequency (p. 107)
- Set by dragging markers **to the right of the spectrogram** (p. 107).
- Right-click the high-low pane → toggle options (p. 107):
  - **Smooth** — apply a **fourth-order Butterworth filter** at the low and high frequency
    boundaries for smoother edges.
  - **Post Warp** — apply the low/high filtering **after** processing spectral warps.
- **Modulation sources (envelopes and LFOs) can be drag-dropped onto the high/low markers** (p. 107).
- Y-axis names: **Freq Lo** (low frequency, near bottom right of display), **Freq Hi** (high
  frequency, near top right) (p. 115).
- UNCLEAR: units/range of the frequency markers (Hz? note names?) not printed.

### 4.4 Operations, waveform display, loop menu, Manual, loop points, crossfade (pp. 108–110)
- Right-click operations: most shared with Sample (p. 71 reference) (p. 108).
- **Show Waveform Display** — toggle waveform strip directly below spectral display (p. 108).
- Loop menu: most options shared with Sample (p. 77 reference) (p. 109).
- **Manual** mode — identical description to Granular: red X|Y dot replaces playhead, SCAN controls
  dot horizontal position, no scanning on note play, modulate position or Y parameter,
  **slicing unavailable** (p. 109).
- LS/LE loop points: identical semantics to Sample §2.7 (p. 110).
- Crossfade: on the **sample loop**, button + drag up, light blue curve (same as Sample; no
  grain/Loop-Grains caveat here) (p. 110).

### 4.5 UNISON (pp. 111–113)
- UNISON field + CPU-color warning (p. 111).
- Settings pane: **MODE** (Linear, Super, Exp, Inv, Random), **STACK**, **DETUNE**, **BLEND**
  (default **75%**, voices > 2 only), **WIDTH**, **RANGE**, **SPAN** (fixed start offset),
  **START** (random start offset), **WARP 1**, **WARP 2** (per-voice warp spread) (pp. 111–113).
- DETUNE/BLEND inside the settings table (like Granular). **No SPAWN PATTERN** (granular-only).
- UNCLEAR: max voices, units, STACK options — not printed.

### 4.6 X|Y control (pp. 114–115)
- Context menu → show X|Y Control → red dot in spectral display; Y axis parameter menu (p. 114).
- Y axis options (p. 115), exact names:
  - **None** — no Y target.
  - **Level** — oscillator level.
  - **Warp** — "The WARP 1 setting."
  - **Warp 2** — "The WARP 2 setting."
  - **Spec Flt Cutoff** — spectral filter cutoff.
  - **Spec Flt Wet/Dry** — spectral filter mix (wet/dry).
  - **Freq Lo** — low frequency marker.
  - **Freq Hi** — high frequency marker.
- Y Axis Modulation Menu appears after selecting a Y target (≠ None); options screenshot-only (p. 115).
- UNCLEAR: Y Axis Modulation Menu option list not transcribed.

### 4.7 SCAN (pp. 116–117)
- **SCAN** knob: speed and direction of sample playback (p. 116).
- Scan menu (p. 116): **Range** — **+/- 200% (default), +/- 400%, +/- 800%**; **Reverse**
  (automatable/modulatable); **Key Track** (same semantics as Granular: fixed vs pitch-proportional
  scan rate); **Lock Scan Rate (to Tempo)**; **Sample Length to BPM** → SCAN becomes **RATE**
  (beats/bars).
- Sample Length to BPM lets drum loops sync to DAW tempo while keyboard pitch changes keep tempo
  consistent (p. 117). Additional controls (p. 117):
  - **Phase Lock** — adjust FFT phases to minimize audible phase change between FFT blocks; less
    "smeared", more faithful to original; suggested for **tonal samples**.
  - **Transients** — preserve transients otherwise smeared by FFT processing; suggested for
    **percussive sounds / drum loops**.
- UNCLEAR: Phase Lock / Transients ranges (knob amount? toggle?) not printed.

### 4.8 CUT (p. 117)
- **CUT** knob — **cutoff of the spectral filter**; determines which frequencies pass / are filtered
  out; remove unwanted high or low spectral content (p. 117).
- UNCLEAR: units (Hz?), range, filter slope/type of the CUT filter (distinct from the FILTER mask?)
  not printed; interaction between CUT and the FILTER curve not described.

### 4.9 FILTER (spectral filter mask) (pp. 117–121)
- Three sources: **custom filter curve**, **filter preset**, or **a wavetable as the filter** (p. 117).
- Custom curve: click **FILTER display** → **spectral filter editor** dialog ("Spectral Filter Mask
  Editor") (pp. 117–118). Editing operations (pp. 118–119):
  - **Double-click** — add a new point to the mask or remove an existing point.
  - **Drag a point** — move it.
  - **Drag a curve point** — create/modify curve between points.
  - **Option/Alt drag a point** — move constrained to current grid.
  - **Option/Alt drag a curve point** — create/modify curves between **all points simultaneously**.
  - **Click and drag to select** — multi-select points, drag together.
  - **GRID** field — click-drag to set number of grid divisions; double-click to type value (p. 119).
- Presets: in filter editor, menu button → choose factory preset; modify after load; **save** presets
  via menu; **Default** returns to the draft filter curve (p. 120).
- Wavetable filter: **right-click FILTER display** → choose a curve (wavetable) in context menu;
  thumbnail indicates selection; **filter not editable when a wavetable is selected**; right-click →
  **Curve Filter** to return to custom curve editing (pp. 120–121).
- UNCLEAR: mask axis units (frequency vs amplitude/gain), GRID range, preset names — not printed.

### 4.10 MIX (p. 121)
- **MIX** knob — balance between **wet (processed) and dry (unprocessed)** signal (p. 121).
- Y-target name: **Spec Flt Wet/Dry** (p. 115).
- UNCLEAR: range/units (presumably %, not printed).

### 4.11 Warp mode (p. 121)
- Default **OFF**; click setting → mode menu; **< >** arrows; knob = depth; "manipulate the
  playback/sound of the sample"; reference "Exploring the Warp Modes" p. 49 (p. 121).
- **Post Warp** option (p. 107) confirms spectral warps are processed before hi/lo filtering when enabled.
- UNCLEAR: whether spectral warp modes are the same list as wavetable warp modes or a
  spectral-specific set; p. 49 list is presented under "Using Wavetable Oscillators".

### 4.12 PAN / LEVEL (p. 121)
- **PAN** — stereo placement of the sample; **LEVEL** — oscillator output volume.

### 4.13 Switch to Wavetable (p. 122)
- Spectral menu → hover **Switch to Wavetable** → import options (p. 291 reference) → Wavetable mode.

---

## 5. Shared across sample-based engines

### 5.1 Engine switching (pp. 58, 67, 69, 84, 85–86, 103–105, 122)
- All modes selected from the **oscillator header menu** on OSC A / OSC B / OSC C:
  **Multisample** (p. 58), **Sample** (p. 69), **Granular** (p. 85), **Spectral** (p. 104).
- **Sample continuity**: switching between Sample ↔ Granular ↔ Spectral keeps the already-chosen
  sample visible in the new mode's display (pp. 69, 86, 105).
- **Multisample → Sample**: menu **Switch to Single Sample** loads last-played note (p. 67).
- **Sample / Granular / Spectral → Wavetable**: menu **Switch to Wavetable** with shared import
  options (details p. 291, outside scope) (pp. 67, 84, 103, 122).

### 5.2 Shared sample infrastructure (pp. 71, 74, 77, 88, 108–109)
- **Sample operations** right-click menu: defined in Sample mode (pp. 71–73); "All operations
  available in Sample mode are also available when working in Granular and Spectral modes" (p. 71);
  Granular/Spectral sections say "**Most** of the operations … also available in Sample mode"
  (pp. 88, 108) — wording asymmetry, differences not enumerated.
- **Slicing**: identical process in Sample, Granular, Spectral (p. 74); unavailable in **Manual**
  mode (pp. 89, 109).
- **Loop menu**: Sample options (pp. 77–78) shared with Granular/Spectral (pp. 89, 109);
  Granular adds **Loop Grains** (p. 89); Granular and Spectral add **Manual** (pp. 89, 109).
- **LS/LE loop point semantics** identical in all three (pp. 79, 90, 110).
- **Crossfade**: Sample/Spectral = loop crossfade (pp. 79, 110); Granular = per-grain crossfade
  requiring Loop Grains (p. 90).
- **Unison core** (all four engines): UNISON voice count field with CPU color warning; MODE
  (Linear/Super/Exp/Inv/Random), STACK, WIDTH, RANGE; DETUNE (+/- offset, unison > 1); BLEND
  (default 75%, voices > 2). Per-engine extras: Multisample = WARP 1/WARP 2 spread, no START/SPAN;
  Sample = START/SPAN + WARP 1/WARP 2; Granular = START/SPAN + SPAWN PATTERN (Together/Even/Exp/
  Random), no warp-spread rows; Spectral = START/SPAN + WARP 1/WARP 2 (pp. 63–66, 81–83, 93–95,
  111–113).
- **PAN / LEVEL**: identical definitions in all four engines (pp. 66, 84, 102, 121).

### 5.3 Warp modes applicable to sample-based engines (pp. 66, 83, 99, 121; reference pp. 49–56)
- Every engine section (Multisample p. 66, Sample p. 83, Granular p. 99, Spectral p. 121) uses the
  same warp UI description — default **OFF**, mode menu, **< >** arrows, knob = **depth** — and
  defers to **"Exploring the Warp Modes" on page 49** without listing engine-specific subsets.
- The p. 49–56 catalog (presented under "Using Wavetable Oscillators") lists, by category:
  - **Off**
  - **Sync** (with **WARP Var** fader: hard sync → soft sync)
  - **Alt Warp**: **Bend +**, **Bend -**, **Bend +/-**, **PWM**, **Asym +**, **Asym -**, **Asym +/-**,
    **Flip**, **Mirror**, **Remap 1**, **Remap 2**, **Remap 3**, **Remap 4**, **Quantize**, **Odd/Even**
  - **Filter**: **LPF**, **HPF**, **Tube**
  - **Distortion**: **Soft Clip**, **Hard Clip**, **Diode 1**, **Diode 2**, **Linear Fold**,
    **Sine Fold**, **Zero-Square**, **Asym**, **Rectify**, **Sine Shaper**, **Stomp Box**,
    **Tape Sat.**, **Soft Sat.**
  - **FM**: **FM (from other oscillator)** e.g. FM (B)/FM (C), **FM (Noise)**, **FM (Sub)**,
    **FM (Filter 1)**, **FM (Filter 2)**; **Thru-Zero**, **Exp**, **Linear**
  - **PD**: **PD (from other oscillator)** e.g. PD (B)/PD (C), **PD (Noise)**, **PD (Sub)**,
    **PD (Filter 1)**, **PD (Filter 2)**, **PD (Self)**
  - **AM**: **AM (from other oscillator)** e.g. AM (B)/AM (C), **AM (Noise)**, **AM (Sub)**,
    **AM (Filter 1)**, **AM (Filter 2)**
  - **RM**: **RM (from other oscillator)** e.g. RM (B)/RM (C), **RM (Noise)**, **RM (Sub)**,
    **RM (Filter 1)**, **RM (Filter 2)**
  - **Swap Warps** — swaps WARP 1 (left) and WARP 2 (right) modes
- Two warp slots (**WARP 1 / WARP 2**) are implied for Multisample/Sample/Spectral by unison
  warp-spread settings; Granular Y-targets reference **WARP A / WARP B** naming (p. 97).
- UNCLEAR: The guide does not state which of these modes are actually offered per sample engine
  (the Granular warp-settings pane on p. 99 and all warp menus are screenshots). Cannot confirm
  from text whether e.g. Sync/FM/PD apply to Sample/Granular/Spectral or whether spectral has a
  distinct warp set.

---

## 6. Consolidated UNCLEAR list

1. Multisample: units/ranges of envelope A/H/D/S/R (only DELAY explicitly ms; BPM Sync beats/bars) (pp. 61–62).
2. Multisample: VEL TRACK / RAND ranges, units, and enable mechanism (p. 62).
3. Multisample: TIMBRE range/units; behavior without zone mapping; whether SFZ zones/key/velocity
   ranges/round-robin are viewable or editable in UI (pp. 59–60, 63).
4. All engines: maximum UNISON voice count; DETUNE units (cents/semitones?); RANGE/WIDTH/STACK
   units and STACK option list (pp. 64–66, 81–83, 94–95, 111–113).
5. Sample: LS/LE field units; crossfade amount units/range; start/end numeric entry (pp. 71, 79).
6. Sample: semantics of 100% SCAN; One-shot behavior after note release; whether Relative Loop /
   Link Loop Length / Exit Loop on Release are toggles vs exclusive modes (pp. 77–80).
7. Granular: "+/400%" printed in scan Range (presumed +/- 400%) (p. 100); "Gain length" typo in
   LENGTH Free option (p. 102).
8. Granular: numeric ranges for SCAN, DENS (Hz / grain count), LENGTH (s/ms/%), Max Grains,
   window AMOUNT/SKEW and all randomization knobs; SKEW direction semantics (pp. 91, 99–102).
9. Granular: contents of warp-settings pane (p. 99) and location of Rand Window / Rand Skew /
   Rand Warp / Rand Warp 2 controls; whether RAND (LEVEL) knob = "Rand Gain" Y target (pp. 97, 102).
10. Granular/Spectral: Y Axis Modulation Menu options (screenshot-only) (pp. 98, 115).
11. Granular/Spectral: X-axis semantics outside Manual mode (pp. 89, 96, 109, 114).
12. Granular vs Sample operations: "All" (p. 71) vs "Most" (pp. 88, 108) — which operations differ.
13. Spectral: FFT size/hop/overlap/resynthesis details; Phase Lock / Transients control type and
    range; Freq Hi/Lo units; CUT units/range and its relationship to the FILTER mask; mask editor
    axis units and GRID range; MIX range (pp. 104, 107, 116–121).
14. Shared: exact warp-mode availability per sample engine (menus are images; p. 49 catalog is
    wavetable-framed); WARP 1/WARP A and WARP 2/WARP B naming inconsistency (pp. 49–56, 97).
15. Naming inconsistencies as printed: "ExpDec" (p. 92) vs "Exp Dec Rev" (p. 93); granular Y table
    "Warp 2 → The WARP B setting" vs spectral "Warp 2 → The WARP 2 setting" (pp. 97, 115).

---

## Appendix: complete observed corpus strings (data-driven cross-check)

Generated from `tools/serum/corpus_scan.py --json` (2026-12-08). EVERY type/mode string
observed in the 626-preset corpus is listed here with its manual mapping or an explicit
UNRESOLVED + probe owner. Regression: `python3 tools/serum/corpus_scan.py --cross-check
docs/serum2-parity-inventory.md` must print CROSSCHECK-OK. 'probable' = family/name
inferred, exact variant confirmed by the owning phase's probe before implementation.


### Filter type strings (VoiceFilter.kParamType; absent = default, probe P-3)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| MgL24 | 41 | MG Low 24 (FAT) |
| LadderEMS | 40 | EMS Ladder (SMOOTH) |
| LadderMg | 36 | MG Ladder (SMOOTH) |
| MgL18 | 35 | MG Low 18 (FAT) |
| H18 | 33 | High 18 SVF |
| H12 | 31 | High 12 SVF |
| MgL6 | 30 | MG Low 6 (FAT) |
| H24 | 23 | High 24 SVF |
| Diffuser | 22 | Diffusor (STAGES; spelling differs) |
| DirtyMg | 21 | MG Dirty (PAIN) |
| LH12 | 21 | Multi LH dual-SVF, 12 dB (probable; exact variant probe P-3) |
| LadderAcid | 20 | Acid Ladder (SMOOTH) |
| HP12 | 19 | Multi HP dual-SVF, 12 dB (probable; exact variant probe P-3) |
| L12 | 16 | Low 12 SVF |
| L18 | 16 | Low 18 SVF |
| L24 | 15 | Low 24 SVF |
| RM | 15 | Ring Mod (SPREAD) |
| CombP | 14 | UNRESOLVED — probe P-3 |
| B12 | 13 | Band 12 (probable) |
| B24 | 12 | Band 24 (probable) |
| Wsp | 12 | Wsp (MORPH) |
| Reverb1 | 10 | Misc Reverb (DAMP), variant 1 (probable) |
| Phase24P | 9 | UNRESOLVED — probe P-3 |
| BandReject | 8 | Bandreject (WIDTH) |
| Exp | 8 | Exp MM (probable; ExpBPF also observed) |
| ExpBPF | 8 | Exp BPF |
| LNH24 | 8 | Flanges LNH morph, 24 dB (probable; exact variant probe P-3) |
| BPN12 | 7 | Flanges BPN morph, 12 dB (probable; exact variant probe P-3) |
| H6 | 7 | High 6 SVF |
| PZ_SVF | 7 | UNRESOLVED — probe P-3 |
| Comb2 | 6 | UNRESOLVED — probe P-3 |
| CombH6N | 6 | UNRESOLVED — probe P-3 |
| FormantTWO | 6 | Formant-II (probable) |
| Allpasses | 5 | UNRESOLVED — probe P-3 |
| LBH24 | 5 | Flanges LBH morph, 24 dB (probable; exact variant probe P-3) |
| DJMixer | 4 | UNRESOLVED — probe P-3 |
| FlangeP | 4 | UNRESOLVED — probe P-3 |
| FormantONE | 4 | Formant-I (probable) |
| PP12 | 4 | Multi PP dual-SVF, 12 dB (probable; exact variant probe P-3) |
| Scream | 4 | UNRESOLVED — probe P-3 |
| BN12 | 3 | Multi BN dual-SVF, 12 dB (probable; exact variant probe P-3) |
| BP12 | 3 | Multi BP dual-SVF, 12 dB (probable; exact variant probe P-3) |
| L6 | 3 | Low 6 SVF |
| LB12 | 3 | Multi LB dual-SVF, 12 dB (probable; exact variant probe P-3) |
| BPN24 | 2 | Flanges BPN morph, 24 dB (probable; exact variant probe P-3) |
| CombH6P | 2 | UNRESOLVED — probe P-3 |
| CombN | 2 | UNRESOLVED — probe P-3 |
| Combs | 2 | UNRESOLVED — probe P-3 |
| DistComb1BP | 2 | Dist.Comb 1 BP (probable) |
| DistComb2LP | 2 | UNRESOLVED — probe P-3 |
| FlangeHL6N | 2 | UNRESOLVED — probe P-3 |
| FlangeL6P | 2 | UNRESOLVED — probe P-3 |
| FlangeN | 2 | UNRESOLVED — probe P-3 |
| FlangePhase12HL6P | 2 | UNRESOLVED — probe P-3 |
| LN12 | 2 | Multi LN dual-SVF, 12 dB (probable; exact variant probe P-3) |
| LNH12 | 2 | Flanges LNH morph, 12 dB (probable; exact variant probe P-3) |
| LPH24 | 2 | Flanges LPH morph, 24 dB (probable; exact variant probe P-3) |
| N12 | 2 | Notch 12 (probable) |
| Phase48H6P | 2 | UNRESOLVED — probe P-3 |
| RMT | 2 | Ring Modx2 (probable) |
| Scream3LP | 2 | Scream LP (probable) |
| ADD_BASS | 1 | UNRESOLVED — probe P-3 |
| CombHL6N | 1 | UNRESOLVED — probe P-3 |
| CombHL6P | 1 | UNRESOLVED — probe P-3 |
| CombL6N | 1 | UNRESOLVED — probe P-3 |
| DistComb1LP | 1 | UNRESOLVED — probe P-3 |
| DistComb2BP | 1 | UNRESOLVED — probe P-3 |
| FlangeH6P | 1 | UNRESOLVED — probe P-3 |
| FlangeHL6P | 1 | UNRESOLVED — probe P-3 |
| FormantTWB | 1 | UNRESOLVED — probe P-3 |
| HB12 | 1 | Multi HB dual-SVF, 12 dB (probable; exact variant probe P-3) |
| HEQ12 | 1 | UNRESOLVED — probe P-3 |
| HN12 | 1 | Multi HN dual-SVF, 12 dB (probable; exact variant probe P-3) |
| LBH12 | 1 | Flanges LBH morph, 12 dB (probable; exact variant probe P-3) |
| N24 | 1 | Notch 24 (probable) |
| NN12 | 1 | Multi NN dual-SVF, 12 dB (probable; exact variant probe P-3) |
| Phase24N | 1 | UNRESOLVED — probe P-3 |
| Phase36N | 1 | UNRESOLVED — probe P-3 |
| Phase36P | 1 | UNRESOLVED — probe P-3 |
| Phase48HL6P | 1 | UNRESOLVED — probe P-3 |
| Phase48N | 1 | UNRESOLVED — probe P-3 |
| Phase48P | 1 | UNRESOLVED — probe P-3 |
| ZDF_A | 1 | UNRESOLVED — probe P-3 |

### Warp menu strings (WTOsc.kParamWarpMenu / kParamWarpMenu2)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| kPD_OSC | 115 | PD (B) (probable) |
| kSync | 111 | Sync (+Var soft-sync) |
| kFM_OSC | 76 | FM (B) (probable: OSC=osc B, OSC2=osc C) |
| kPD_SUB | 70 | PD (Sub) |
| kDistTube | 54 | Dist Tube |
| kFM_SUB | 46 | FM (Sub) |
| kBendPos | 44 | Bend + |
| kPD_OSC2 | 39 | PD (C) (probable) |
| kPWM | 32 | PWM |
| kRM_OSC | 25 | RM (B) (probable) |
| kBendPosNeg | 23 | Bend +/- |
| kFM_NOISE | 21 | FM (Noise) |
| kFilterLPF | 21 | Filter LPF |
| kRM_SUB | 18 | RM (Sub) |
| kAM_OSC | 16 | AM (B) (probable) |
| kFM_OSC2 | 16 | FM (C) (probable) |
| kDistSoftSat | 15 | Dist Soft Sat. (probable) |
| kBendNeg | 14 | Bend - |
| kDistSoftClip | 11 | Dist Soft Clip (probable) |
| kSelfPD | 11 | PD (Self) |
| kDistDiode1 | 8 | Dist Diode 1 (probable) |
| kDistDiode2 | 8 | Dist Diode 2 (probable) |
| kQuantize | 8 | Quantize |
| kRM_OSC2 | 8 | RM (C) (probable) |
| kEvenOdd | 7 | Odd/Even (probable) |
| kFilterHPF | 7 | Filter HPF |
| kPD_NOISE | 7 | PD (Noise) |
| kDistTapeSat | 6 | Dist Tape Sat. (probable) |
| kDLM | 5 | UNRESOLVED — probe P-6 |
| kDistHardClip | 5 | Dist Hard Clip (probable) |
| kDistStompBox | 5 | Dist Stomp Box (probable) |
| kFMX_NOISE | 5 | UNRESOLVED — probe P-6 |
| kFM_FILT1 | 5 | UNRESOLVED — probe P-6 |
| kASYMPos | 4 | Asym + (probable) |
| kDistAsym | 4 | Dist Asym (probable) |
| kDistLinFold | 4 | Dist Linear Fold (probable) |
| kDistSinFold | 4 | Dist Sine Fold (probable) |
| kDistZeroSquare | 4 | Dist Zero-Square (probable) |
| kFlip | 4 | Flip |
| kRM_NOISE | 4 | RM (Noise) |
| kAM_NOISE | 3 | AM (Noise) |
| kDistSineShaper | 3 | Dist Sine Shaper (probable) |
| kFMP_OSC | 3 | UNRESOLVED — probe P-6 |
| kPD_FILT1 | 3 | UNRESOLVED — probe P-6 |
| kPD_FILT2 | 3 | UNRESOLVED — probe P-6 |
| kASYMNeg | 2 | Asym - (probable) |
| kFMP_NOISE | 2 | UNRESOLVED — probe P-6 |
| kRM_FILT2 | 2 | UNRESOLVED — probe P-6 |
| kAM_OSC2 | 1 | AM (C) (probable) |
| kAM_SUB | 1 | AM (Sub) |
| kASYMPosNeg | 1 | Asym +/- (probable) |
| kDistRectify | 1 | Dist Rectify (probable) |
| kFMP_OSC2 | 1 | UNRESOLVED — probe P-6 |
| kFMX_OSC | 1 | UNRESOLVED — probe P-6 |
| kFMX_OSC2 | 1 | UNRESOLVED — probe P-6 |
| kRM_FILT1 | 1 | UNRESOLVED — probe P-6 |
| kRemap_1 | 1 | Remap 1 |
| kRemap_3 | 1 | Remap 3 |
| kRemap_4 | 1 | Remap 4 |

### Reverb type strings (FXReverb.kParamType; absent = PLATE default)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| kHall | 256 | HALL |
| kVintage | 87 | VINTAGE |
| kAbyss | 41 | UNRESOLVED — not among manual's 5 types (probe P-9) |
| kSpace | 20 | NITROUS sub-mode 'Space' per manual p176-177, stored as top-level type in 2.0.x (probable; probe P-9) |

Manual reverb types: PLATE (default), HALL, VINTAGE, NITROUS (sub-modes Space/Marble/Rectangle/Hexagon/Box), BASIN. NITROUS/BASIN never appear as kParamType strings in the corpus — storage form probe P-9.


### Distortion mode strings (FXDistortion.kParamMode; absent = Tube)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| kOverdrive | 52 | Overdrive (probable; FX-menu probe P-2) |
| kDownsample | 48 | Downsample |
| kTapeSat | 41 | Tape Sat. (probable) |
| kDiode1 | 38 | Diode 1 (probable) |
| kSoftClip | 30 | Soft Clip (probable) |
| kDiode2 | 29 | Diode 2 (probable) |
| kSoftSat | 28 | Soft Sat. (probable) |
| kAsym | 21 | Asym (probable) |
| kSineShaper | 14 | Sine Shaper (probable) |
| kHardClip | 11 | Hard Clip (probable) |
| kStompBox | 8 | Stomp Box (probable) |
| kZeroSquare | 8 | Zero-Square (probable) |
| kSinFold | 6 | Sine Fold (probable) |
| kXShaper | 6 | X-Shaper |
| kRectify | 5 | Rectify (probable) |
| kLinFold | 4 | Linear Fold (probable) |
| kXShaperAsym | 1 | X-Shaper (Asym) |

### Sub shape strings (SubOsc4.kParamShape)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| kTriangle | 33 | Triangle |
| kRoundRect | 29 | Rounded Rect |
| kSaw | 21 | Saw |
| kSquare | 21 | Square |
| kPulse | 10 | Pulse |

### Noise type strings (NoiseOsc3.kParamNoiseType)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| White | 62 | White |
| Geiger | 16 | Geiger |
| Pink | 12 | Pink |
| Brown | 3 | Brown |

### Oscillator engine tokens (OscillatorN.kParamType)

| Preset string | Uses | Manual mapping / status |
|---|---|---|
| kOsc_Wavetable | 1403 | Wavetable (ALIAS of canonical kOsc_WT; factory corpus NEVER writes the type for WT — absent MUST map to WT) |
| kOsc_MultiSample | 246 | Multisample instrument |
| kOsc_Sample | 110 | Sample instrument |
| kOsc_Granular | 66 | Granular |
| kOsc_Spectral | 53 | Spectral |
