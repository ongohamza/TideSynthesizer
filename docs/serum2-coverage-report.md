# Serum 2 Factory Conversion — Coverage Report (P5)

Converted presets: 626 (best-effort; full parity P6–P13).
Presets with coverage notes: 626. Presets referencing a Serum wavetable: 543.
WT positions spread across the scale: 435 mid-scale presets.
Mapped modulation routes: 2282 (2239 host-param rows + 43 module-tree rows 8-63).

## Deferred feature note occurrences (phase owner):

- P5b: 5634 notes
- P5: 2092 notes
- P10: 1275 notes
- P6: 674 notes
- P5 source-id decode: 625 notes
- P7-P9 racks: 610 notes
- P5 assignable: 601 notes
- P11/P12/P13: 479 notes
- P3 tail: 207 notes
- osc 2 wavetable missing/unresolved: 39 notes
- osc 1 wavetable missing/unresolved: 31 notes
- osc 3 wavetable missing/unresolved: 15 notes

P5 maps verified Serum mod-source ids (LFO n=5+n, Macro n=24+n; 100% corpus
co-occurrence). 64-slot matrix, 8 assignable macros, LFO2-10 and ENV1-4 sources,
note/velocity/aftertouch/random performance sources. Env curve law, LFO tension/mode,
per-voice matrix and synced-LFO rate law are tracked P5b/P6. Every preset loads and
plays best-effort; dropped/approximated features are recorded per preset in `coverage`.
No Xfer audio content is embedded (parameter data only; see PROVENANCE.md).
