# Serum 2 Factory Bank — Provenance & License Note

`bank.json` holds **converted parameter data** (Tide Patch v2) for the 626 Serum 2
factory presets, produced by `src/patch/convert.rs` from the user's own installed
Serum 2 factory library (`~/Documents/Xfer/Serum 2 Presets/Presets/Factory`).

## What is and isn't here
- **Here:** synthesis parameter values (oscillator pitch/position/warp/unison,
  filter, envelope, LFO, macro, modulation-route, FX and arp settings) expressed
  in Tide's schema, plus per-preset `coverage` notes and the Serum `category`,
  `name`, `author`, `tags`. These are factual sound-design settings.
- **NOT here:** any Xfer Records audio content — no wavetables, samples,
  multisamples, impulse responses, LFO shapes, or preset files. Wavetable paths
  (`osc_wt`, `content.wavetables`) are *references* resolved at runtime against
  the user's own Serum 2 installation (`ContentRegistry`, `TIDE_SERUM_ROOT`).

## License / redistribution
Serum 2 and its factory library are © Xfer Records. The user owns a licensed
copy. This converted bank is for **personal use** with that licensed copy.
**Public redistribution of this bank (or the referenced Xfer content) requires
Xfer Records' permission.** Do not ship this bank in a public release without
clearing rights; the runtime content resolver intentionally keeps Xfer audio
out of this repository and its binaries.

## Regeneration
```
TIDE_BUILD_BANK=1 TIDE_SERUM_ROOT="$HOME/Documents/Xfer/Serum 2 Presets" \
  cargo test --locked --release --features standalone --lib -- --ignored generate_serum_bank
```
Conversion is best-effort (P4); full Serum parity arrives in P5–P13. Every
dropped/approximated feature is recorded per preset in `coverage`.
