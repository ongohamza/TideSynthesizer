# Factory content recovery — staged asset (Prompt 01)

**Status:** recovered + verified against source; STAGED ONLY. The runtime seed bank is
NOT modified by Prompt 01. Wiring the tuned bank into runtime happens at Prompt 06/16
with explicit version IDs and old-state migration.

## Version IDs (compatibility decision)
- `tide-original` — the CURRENT runtime seed bank (`src/frames.rs`, 5 vectors, sine-ish
  endpoint). Kept stable so old saved states keep their sound.
- `tide-tuned-20261129` ("Tide Tuned") — recovered tuned bank, staged at
  `assets/factory/tide-tuned-20261129.json`.

## Provenance / verification
- Source: `latest -> runs/verified/build-00050-1796010705593601137` (ignored symlink,
  inspected read-only; NOT used at runtime).
- `latest/src/frames.rs` FRAMES == reference/FACTORY_RECOVERY.md TUNED vectors (exact):
  [0.7878,0.1608,0.0305,0.0103,0.0106], [0.6141,0.0499,0.2526,0.0205,0.0629],
  [0.4547,0.239,0.1512,0.0923,0.0628], [0.5224,0.0151,0.3117,0.0151,0.1357],
  [0.5007,0.0989,0.1002,0.0611,0.2391].
- `latest/presets.json` = 13 presets (Init + Bass/Keys/Lead/Pad I–III); physical
  5-tuples [shape, attack_ms, release_ms, tone_hz, level] match FACTORY_RECOVERY exactly.
- Current `src/frames.rs` seed == FACTORY_RECOVERY SEED (0.93667 …), confirming the
  runtime still uses the original bank (no silent overwrite).
- Staged asset transcribed programmatically from `latest/` (5 frames, 13 presets) with
  derived tags Bass/Keys/Lead/Pad; no fabricated collection size.

## Not done in P01 (deliberate)
- No runtime bank/preset change; no `latest/` runtime dependency; no copy of old
  `latest/src/lib.rs`/editor. Vendor confirmed tracked (`git rev-parse HEAD:vendor`
  = 8b5981443dadfbef5ac7c7dfdc0b41a6b78df4a7) and `[patch.crates-io]` applies on
  reproducible `--locked` build.