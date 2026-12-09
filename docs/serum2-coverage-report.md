# Serum 2 Factory Conversion — Coverage Report (P4)

Converted presets: 626 (best-effort mapping; full parity P5–P13).
Presets with coverage notes (dropped/approximated features): 626 (100%).
Presets referencing a Serum wavetable: 543.

## Most common deferred features (phase owner):

- P5: 6526 presets
- P10: 1649 presets
- P5 assignable: 626 presets
- P5 full matrix: 625 presets
- P7-P9 racks: 610 presets
- P11/P12/P13: 475 presets
- P6: 472 presets
- P3 tail: 207 presets

## Interpretation
Every preset loads and plays best-effort. Features listed above are
recorded per preset in `coverage` and arrive in their owning phase (P5 modulation,
P6 filters, P7–P9 FX, P10 sub/noise/voicing, P11 sampler, P12 granular, P13 spectral).
Wavetable paths resolve at runtime from the user's Serum 2 install; missing tables
fall back to the seed bank (noted). No Xfer audio content is embedded.
