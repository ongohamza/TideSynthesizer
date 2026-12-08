# Vendor NOTICE — Serum 2 preset-format data tables

Generated: 2026-12-08
Applies to: `src/serum/defaults.json` (module defaults, source-id map, parameter laws)

This directory contains **format facts and measurements only** (parameter
storage units, knob curves, default values, module/type identifiers) ported
from third-party reverse-engineering projects. **No Xfer Records factory
preset CONTENT is redistributed here** — no presets, wavetables, samples,
LFO shapes, or any other creative/audio content from Serum or its factory
library. Serum is a product of Xfer Records; this project is not affiliated
with or endorsed by Xfer Records.

---

## Source 1: wiillownet/serum2-preset-loader — MIT (PORTED)

- Repository: https://github.com/wiillownet/serum2-preset-loader
- License: **MIT** (verified by fetching `LICENSE` on the `main` branch, 2026-12-08)
- Copyright line (exact): `Copyright (c) 2026 wiillownet`

All numeric values in `defaults.json` come from this repository. Its parameter
curves were measured on **Serum 2.1.5** (processor `version` 11.0) through
DawDreamer at 21 points per parameter; an absent field in a `.SerumPreset`
means the value equals Serum's default.

### Files used

| File | What was ported |
|---|---|
| `LICENSE` | License text + copyright line (below) |
| `README.md` | Oscillator type-field table (WTOsc / MultiSampleOsc / GranularOsc / SpectralOsc laws + defaults); filter cutoff display law; envelope curves stored as `50.0`; filter types stored as names (`"MgL6"`); MPE read-back defaults (off / 0 / 48); version-migration caveats; `kOsc_WT` default |
| `src/serum2_preset_loader/params.py` | 29 measured DAW parameters: unison / detune / WT-pos for Osc A/B/C, cutoff / reso for Filter 1/2, attack / decay / sustain / release for Env 1–4 (norms, stored-unit laws, exact defaults) |
| `src/serum2_preset_loader/converter.py` | FX type ids 0–15 and per-type parameter counts (`_FX_PARAM_COUNTS`); `Arp.activeClip = 0`; macro `kParamValue` 0..100; `kUIParamMixOrGain` 0.0 fallback; version markers 11.0 / "2.1.5"; XferJson envelope version 2 |
| `tests/fixtures/serum2_subset_map.json` | 21-point measurement data corroborating `params.py` (DawDreamer 0.9.0 probe, Serum 2.1.5) |
| `tests/test_converter.py` | Format examples only: LFO `kParamRate` stored in real units (3.276), `kParamMode` as name string ("Free") — cited as examples, NOT as defaults |
| `tests/test_serum_host.py` | MPE read-back defaults; `noteOnExpressionCompat` / `roundingModeCompat` forced on for version < 11.0 |
| `docs/DERIVATION.md` | Module inventory (Env0..3, LFO0..9, ModSlot0..63, Oscillator0..4, …) |
| `docs/decisions.md` | Env2–4 attack default differs from Env1; FX parameters were never mapped in that project (baseline had no FX); every OscillatorN keeps a WTOscN submodule |

### MIT license text (verbatim from the repository LICENSE)

```
MIT License

Copyright (c) 2026 wiillownet

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## Source 2: btesser/serum2vital — GPL-3.0-or-later (EXCLUDED, NOT PORTED)

- Repository: https://github.com/btesser/serum2vital
- License: **GPL-3.0-or-later** — verified by fetching `LICENSE` on the `main`
  branch (2026-12-08): it is the verbatim GNU General Public License v3.0
  template (SPDX: `GPL-3.0-or-later`), with **no copyright line** filled in.
  The README states: *"The project is licensed under the GPL-3.0-or-later
  (`LICENSE`): the Vital parameter table it ships and regenerates from is
  GPL-3.0 code from the Vital repository."* Repository owner: btesser.
- **This is NOT MIT and NOT compatible with this port.** Tide declares no
  license (no LICENSE file, no `license` field in Cargo.toml), so GPL-3.0
  material cannot be incorporated; even under an MIT Tide, GPL-3.0 data could
  not be redistributed under MIT terms.

Per the porting instructions ("If either is NOT MIT/compatible, do NOT copy
its data"), **no data values were copied from this repository**. Only
`LICENSE`, `README.md` and `docs/FORMATS.md` were read, for license
verification and to identify what remains unported. `docs/FORMATS.md` carries
no separate per-file license; it is part of the GPL-licensed project.

### What this means for defaults.json

The following items exist in serum2vital but were **deliberately left in
`probe_needed`** instead of ported:

- `S2_FX_DEFAULTS` (Serum 2 FX module defaults) — all 16 FX module types
- `SERUM2_SOURCES` (modulation source-id map details; ids 13–15, 39–44)
- Synced LFO rate law and its 15-step table (`lfo_sync`)
- Reverb per-type RT60 laws (`fx_common.serum2_reverb_rt60`)
- Delay sync bounds (`fx_common.DELAY_SYNC_BOUNDS`)
- FX synced rate runs (`fx_common.FX_RATE_RUNS`)

The `source_ids` skeleton in `defaults.json` was supplied by the porting task
itself; it could not be cross-checked against the MIT source (wiillownet does
not document modulation source ids). Ids 13–15 and 39–44 remain `"?"`.

If the parent session later establishes a compatible licensing path (e.g.
Tide adopts GPL-3.0-or-later, obtains permission, or independently re-measures
these values against an installed Serum 2.1.5), the `probe_needed` entries
list exactly what to recover.

---

## What was ported (summary)

- **Real default values:** Env (attack/decay/sustain/release, per-instance
  attack norms), Oscillator (type/unison/detune), WTOsc (table pos, unison WT
  pos, initial/random phase), MultiSampleOsc (6 of 8 env/timbre fields),
  GranularOsc (density, grain length, reverse, window), SpectralOsc (filter
  shift/wet-dry, freq lo/hi), VoiceFilter (freq, reso), Global (MPE read-back
  defaults), Arp (activeClip).
- **Laws ported:** all measured knob→stored curves above (32·n⁵ s envelopes,
  n² detune, 1+255n WT pos, 1000n⁴ density, 10n⁴ grain length, 10·2205ⁿ Hz,
  etc.); FX type-id → parameter-count table; menu/name-string storage facts;
  partial `env_curve` fact (curves stored as 50.0).
- **probe_needed:** LFO, NoiseOsc, SubOsc, SampleOsc (warp), MultiSampleOsc
  attack/release defaults, GranularOsc BPM-mode laws, VoiceFilter type
  field/default, Env curve semantics, Macro default value, remaining Global
  and Arp params, all 16 FX modules' defaults, ModSlot, RoutingSlot,
  source ids 13–15 / 39–44, and the four GPL-only laws (lfo_sync steps,
  reverb_rt60, delay_sync_bounds, fx_rate_runs).

## No factory content

Nothing in this directory or in `defaults.json` contains Xfer factory preset
content. These are format facts and measurements (default values, units,
curves, identifiers) describing how Serum 2.1.5 stores parameters — not
presets, sounds, wavetables, or samples. Users must own their own copies of
Serum 2 and its presets.

---

## Schema + accessor contract (P1 consumers)

`module_defaults` values are either **scalars** or **rich objects**
`{"law": ..., "default_norm": ..., "default_stored": ..., "source": ...}`.
Resolution rule for `Module::f32(key, caller_default)`:

1. Entry absent → `caller_default`.
2. Entry scalar → use directly.
3. Entry object → use `default_stored`. Env entries carry per-instance maps
   keyed `Env1..Env4` (Env1's attack default differs from Env2–4); select by
   module instance name (`Env0`→`Env1`, …).

The rich schema is a deliberate improvement over the plan's pinned plain-value
example (ledgered ruling, P0 final review #7); it preserves the measured
knob→stored laws alongside the defaults.

**Canonical oscillator-type token:** `kOsc_WT` (per the MIT source).
`kOsc_Wavetable` is an alias used in Tide docs/scanner output. The factory
corpus NEVER writes `kParamType` for wavetable oscillators — an absent type
MUST map to wavetable.

**source_ids:** unverified factual observations (`source_ids_verified: false`);
ids 39–44/47/48 are corpus-observed but unidentified — probe P-4 (P5) before
the modulation matrix relies on them.

**laws:** GPL-only laws (lfo_sync steps, reverb_rt60, delay_sync_bounds,
fx_rate_runs) are `null` + `probe_needed`; the retained `lfo_sync` description
is an unverified design note (`verified: false`) — P5 must re-measure the
ladder against installed Serum 2.1.5 before use.