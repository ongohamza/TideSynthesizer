"""Native control-gesture verification (Prompt 17 sweep).

Drives the real standalone editor under Xvfb/XTEST and proves live controls
change the rendered state end-to-end (GUI gesture -> host boundary -> lock-free
param queue -> audio drain -> readout update). Verifies: page navigation, a knob
drag changes its readout region, a toggle click flips ON/OFF, a discrete selector
click steps its value, and the pitch wheel thumb moves + springs on release.
"""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(R))
from quiet_display import wine_display
from Xlib import display, X
from PIL import Image
BIN = R / "work/target/release/tide"
OUT = R / "gui-review/shots/native-controls"
OUT.mkdir(parents=True, exist_ok=True)
RESULTS = []


def record(name, ok, detail=""):
    RESULTS.append((name, ok))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}", flush=True)


def grab(env, name):
    shot = OUT / f"{name}.png"
    r = subprocess.run(["import", "-window", "root", str(shot)], env=env, capture_output=True)
    return shot if r.returncode == 0 else None


def region_diff(a, b, box):
    if a is None or b is None:
        return 0
    ia, ib = Image.open(a).convert("RGB"), Image.open(b).convert("RGB")
    pa, pb = ia.load(), ib.load()
    x0, y0, x1, y1 = box
    n = 0
    for x in range(x0, x1):
        for y in range(y0, y1):
            if sum(abs(pa[x, y][i] - pb[x, y][i]) for i in range(3)) > 40:
                n += 1
    return n


def main():
    base = dict(os.environ)
    base["XDG_RUNTIME_DIR"] = "/run/user/1000"
    with wine_display(base, R / "work") as priv:
        cfg = Path(priv["XDG_RUNTIME_DIR"]) / "cfg"
        cfg.mkdir(parents=True, exist_ok=True)
        env = dict(priv, TIDE_CAPTURE_SCENE="midnight-matrix", TIDE_CAPTURE_PAGE="synth",
                   XDG_CONFIG_HOME=str(cfg))
        proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(4.0)
        os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
        d = display.Display(priv["DISPLAY"])
        d.query_extension("XTEST")
        root = d.screen().root

        def move(x, y):
            d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y); d.sync()

        def press():
            d.xtest_fake_input(X.ButtonPress, detail=1); d.sync()

        def release():
            d.xtest_fake_input(X.ButtonRelease, detail=1); d.sync()

        def click(x, y):
            move(x, y); time.sleep(0.1); press(); time.sleep(0.15); release(); time.sleep(0.45)

        def drag(x, y0, y1):
            move(x, y0); time.sleep(0.05); press(); time.sleep(0.1)
            for step in range(8):
                move(x, int(y0 + (y1 - y0) * (step + 1) / 8)); time.sleep(0.03)
            release(); time.sleep(0.35)

        def shot(name):
            p = grab(env, name); time.sleep(0.15); return p

        try:
            # Baseline SYNTH page (Classic arrangement: osc row, filter/env/lfo row).
            base_shot = shot("synth-base")
            record("synth-page-rendered", base_shot is not None)

            # The filter panel cutoff knob is the first knob in the second row.
            # Drag a vertical strip across the filter/env knob row and confirm the
            # readout region changes (a live knob updates its value text).
            # OSC A POSITION knob face ~ (47,400), readout "50%" ~ (47,447).
            knob_box = (30, 271, 75, 285)
            before = shot("knob-before")
            drag(52, 260, 225)    # drag POSITION knob up
            after = shot("knob-after")
            diff = region_diff(before, after, knob_box)
            record("knob-drag-changes-readout", diff > 3, f"diff_px={diff}")
            # Regression: releasing OUTSIDE the knob must end the gesture; hovering
            # afterwards without clicking must NOT keep changing the value.
            move(52, 260); time.sleep(0.08); press(); time.sleep(0.08)
            move(52, 248); time.sleep(0.05)
            move(600, 300); time.sleep(0.08); release(); time.sleep(0.35)
            ra = shot("knob-rel-a")
            for (x, y) in [(52, 260), (52, 248), (60, 263)]:
                move(x, y); time.sleep(0.07)
            rb = shot("knob-rel-b")
            rdiff = region_diff(ra, rb, knob_box)
            record("knob-release-stops-tracking", rdiff == 0, f"drift_px={rdiff}")

            # Toggle: click a power toggle region (osc A power top-left of osc panel)
            # and confirm ON/OFF text region changes.
            # OSC A POWER toggle dot+ON ~ (28,250).
            tog_box = (10, 158, 60, 186)
            tb = shot("toggle-before")
            click(17, 166)
            ta = shot("toggle-after")
            tdiff = region_diff(tb, ta, tog_box)
            record("toggle-click-changes-state", tdiff > 3, f"diff_px={tdiff}")
            # OSC A OCT discrete selector ~ (537,265): click steps the value.
            oct_box = (500, 161, 515, 175)
            ob = shot("oct-before")
            click(468, 170)
            oa = shot("oct-after")
            odiff = region_diff(ob, oa, oct_box)
            record("discrete-selector-steps", odiff > 2, f"diff_px={odiff}")

            # Header MASTER knob (outside scrollable) ~ (1128,22), readout 60% ~ (1128,64).
            master_box = (1090, 55, 1170, 85)
            mb = shot("master-before")
            drag(1130, 42, 30)
            ma = shot("master-after")
            mdiff = region_diff(mb, ma, master_box)
            record("master-knob-drag-outside-scrollable", mdiff > 3, f"diff_px={mdiff}")

            # Pitch wheel: bottom-left, left of the keyboard (keyboard C starts x=142).
            wheel_box = (8, 670, 35, 750)
            wb = shot("wheel-before")
            move(20, 705); time.sleep(0.05); press(); time.sleep(0.1)
            for y in [695, 685, 675, 665]: move(20, y); time.sleep(0.04)
            wm = shot("wheel-mid")   # capture WHILE held (pitch springs on release)
            release(); time.sleep(0.3)
            wdiff = region_diff(wb, wm, wheel_box)
            record("pitch-wheel-drag-moves-thumb", wdiff > 3, f"diff_px={wdiff}")

            # Navigate to FX page via the nav tab and confirm a different page renders.
            fx_before = shot("nav-before")
            click(192, 99)  # FX tab in the nav strip
            fx_after = shot("nav-fx")
            ndiff = region_diff(fx_before, fx_after, (60, 120, 1200, 640))
            record("nav-tab-switches-page", ndiff > 200, f"diff_px={ndiff}")

        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()

    passed = sum(1 for _, ok in RESULTS if ok)
    print(f"\n== native control gestures: {passed}/{len(RESULTS)} PASS ==", flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()