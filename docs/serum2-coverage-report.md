# Serum 2 Factory Conversion — Coverage Report (P4)

Converted presets: 626 (best-effort; full parity P5–P13).
Presets with coverage notes: 626. Presets referencing a Serum wavetable: 543.
WT positions spread across the scale: 435 mid-scale presets. Mapped modulation routes: 1417.

## Deferred feature note occurrences (phase owner):

- P5: 5664 notes
- P10: 1275 notes
- P6: 674 notes
- P5 full matrix: 625 notes
- P7-P9 racks: 610 notes
- P5 assignable: 601 notes
- P11/P12/P13: 479 notes
- P3 tail: 207 notes
- osc 2 wavetable missing/unresolved: 39 notes
- osc 1 wavetable missing/unresolved: 31 notes
- osc 3 wavetable missing/unresolved: 15 notes

Every preset loads and plays best-effort; dropped/approximated features are recorded
per preset in `coverage` and arrive in their owning phase. Wavetable paths resolve at
runtime from the user's Serum 2 install; missing tables fall back to the seed bank.
No Xfer audio content is embedded (parameter data only; see PROVENANCE.md).
