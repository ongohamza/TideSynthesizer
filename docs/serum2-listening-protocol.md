# Serum 2 Parity — Listening Protocol (advisory, async)

Automated gates block commits; listening is an advisory milestone run when the
user is available. Results are logged in `docs/release-qa-report.md` under the
phase's stage section; failures become tracked coverage issues, not commit
blockers. "95%" is judged from these sessions + the law-tests.

## Setup

- **Tide:** `work/target/release/tide` (standalone; build `--release` without
  `--target`). Sample rate 44.1 kHz; buffer 256. Oversampling: match the phase
  under test (Serum default 2x).
- **Serum reference:** Serum 2.1.5 (`Serum2.vst3` installed + licensed in
  `~/.wine`), loaded in the user's usual Wine host. Same sample rate/buffer.
  Load the SAME `.SerumPreset` file from
  `~/Documents/Xfer/Serum 2 Presets/Presets/Factory/…`.
- Match output levels by ear at unity before judging timbre (Serum master volume
  vs Tide level differ; note the offset used).

## Standard MIDI (same in both)

1. A4 (MIDI 69) held 2 s, release, 1 s tail.
2. C4+E4+G4 (60/64/67) chord held 2 s, release, 1 s tail.
3. 1/8-note run C4 D4 E4 F4 G4 A4 B4 C5 at 120 BPM, legato-ish overlap.
4. Velocity passes: repeat #1 at velocity 64, 100, 127.
5. Mod wheel sweep 0→127→0 over 2 s during #1 (macros/wheel routings).

## Reference set (12 presets; category-diverse deterministic picks from the P0 scan, tie-break by sorted path)

| # | Milestone focus | Preset (under Presets/Factory/) | Listen for |
|---|---|---|---|
| 1 | 808 bass / sampler | `Bass/808/808 - Decomposed.SerumPreset` | sample pitch/decay, sub body, macro moves |
| 2 | WT morph pad | `Pad/PD - Amorphic.SerumPreset` | table-pos morph smoothness, unison width, env curves |
| 3 | multisample piano | `Piano/PN - Ambient Piano.SerumPreset` | zone/velocity transitions, release, conv reverb tail |
| 4 | mono lead | `Lead/LD - Analog Crispy Cotton.SerumPreset` | legato glide, porta curve, filter env |
| 5 | granular | `Chord/CH - Beach Club.SerumPreset` | grain density/length, window, scan movement |
| 6 | spectral | `Drum/DR - Rim.SerumPreset` | partials, cut/filter mask, scan |
| 7 | arp | `Arp/ARP - Aardvark.SerumPreset` | pattern, gate, swing, arp FX chain |
| 8 | FX-heavy | `Bass/Reese/BA - Kitchen Sink.SerumPreset` | full rack order, EQ/comp/dist interplay |
| 9 | sub-heavy | `Bass/Acid/BA - 303 Die Treppe.SerumPreset` | sub shape/phase alignment, mono low end |
| 10 | dist-heavy | `Brass/BR - Brass Wall.SerumPreset` | distortion mode character, drive curve |
| 11 | conv reverb | `Bell/BL - Kinderjoy.SerumPreset` | IR tail character/length, wet balance |
| 12 | chorus-wide | `Bell/BL - Wudang Mountain.SerumPreset` | chorus+hyper stereo image, rate sync |

Regenerate picks: `python3 tools/serum/corpus_scan.py` (LISTENING SET section).

## Milestones per phase

M1 P3 (WT parity: #2, #9) · M2 P4 (corpus best-effort: all 12, expect gaps) ·
M3 P5 (modulation: #1, #2, #4, #8) · M4 P6 (filters: #4, #6, #8) ·
M5 P7 (FX I: #8, #10) · M6 P8 (FX II: #7, #12) · M7 P9 (FX III: #3, #11) ·
M8 P10 (voicing/sub/noise: #4, #9) · M9 P11 (sampler: #1, #3) ·
M10 P12 (granular: #5) · M11 P13 (spectral: #6) · M12 P14 (corpus sweep: all 12 +
10 random presets across categories).

## Scoring + log format

Per preset, score 0–5 (0 = wrong/missing, 3 = recognizable, 5 = indistinguishable
in context) for: timbre, envelope/movement, modulation response, stereo image,
FX tail, pitch/glide. Log:

```
### Listening M<N> (phase P<X>, date)
Offset used: Tide level <dB> vs Serum master <dB>
| preset | timbre | env | mod | stereo | fx | pitch | verdict | issue |
|--------|--------|-----|-----|--------|----|-------|---------|-------|
| #2 PD - Amorphic | 4 | 3 | 4 | 4 | 3 | 5 | close | morph zipper at fast LFO → COV-xxx |
```

Verdicts: `match` / `close` / `off` / `broken`. Any `off`/`broken` gets a coverage
issue id (COV-xxx) recorded in the phase's QA stage and tracked to a later phase
or an explicit accepted-limitation note. A phase's listening milestone is
"passed" when no `broken` remains on its focus presets and `off` items are
either fixed or ledgered as accepted limitations with the user's sign-off.
