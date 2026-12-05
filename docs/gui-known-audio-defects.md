# Known audio defects (inherited, deferred)

Recorded per COMMON_CONTRACT "Evidence and stopping rule". These are PRE-EXISTING
from the working tree at baseline (HEAD 9cb97f0) and are NOT fixed or hidden by the
prompt-01 GUI work. They remain deferred to the later audio plan.

## 1. Smoothers advance once per block (release-gate blocker)

`src/lib.rs process()` hoists thirteen `.smoothed.next()` calls out of the
per-sample loop into a single block-level extraction. At BLOCK=240 the smoother
timebase becomes block-dependent. `checks/playback.c` fails:

```
$ wine gui-review-playback.exe <Tide.clap>
Playback check failed at line 278: partial[2] / sum < .01   # frame 0 must be pure sine
```

Reproduced under Wine + private Xvfb (`gui-review/repro-playback.py`) against both
the staged `dist/windows/Tide.clap` (reports line 278 with the staged probe) and the
freshly rebuilt `work/target/x86_64-pc-windows-gnu/release/tide.dll` (line 278 with
`work/gui-review-playback.exe`). Label: **PRE-EXISTING FAIL**. Do not fix in the GUI
phase; do not lower thresholds or edit the test.

## 2. Fourteen of thirty host parameters are inert

All `a_*`/`b_*` oscillator params (on/oct/semi/fine/warp/unison/gain) show Δ=0 in
`checks/param_probe.c`; `src/oscillator.rs` is unused by `process()`. Preserved with
their host identity; the prompt-01 GUI makes even the original five GUI controls
inert, so nothing regressed here.

## 3. Tuned content only in the ignored checkpoint

Source `src/presets.rs` holds Init only; `latest/` (git-ignored) holds 13 tuned
patches and tuned frames. Not restored, overwritten or committed. Deferred recovery
task.

## 4. Legacy filter mix corrupts its history

`self.filtered` doubles as one-pole state and output and is overwritten by the
dry/wet mix (`src/lib.rs`). `self.filter.legacy` is unused. Equations left untouched.

## 5. LP24 cascade reuses one BiquadState

`src/filter.rs` passes the first stage's output back through the same `BiquadState`,
clobbering history. Needs separate state in the future fix; not done here.

## 6. Editor/presets used five parameter keys (now inert by design)

`Controls::ordered()` remains length five and the editor exposed the original five.
Prompt 01 separates render-only `ControlId` from host bindings and makes those five
GUI controls inert; the 30 host params, IDs, defaults, ranges and serialization are
unchanged (verified by `param_probe` before/after).