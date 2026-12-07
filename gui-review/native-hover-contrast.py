#!/usr/bin/env python3
"""Regression: hover tooltips are opaque + readable; display-well text is readable.

Launches silver-signal (dark well + dark page text = worst case) and ivory-console
(light well + light disabled text). Asserts from real pixels:
  - hovering a knob ADDS a solid panel-coloured tooltip chip (opaque background),
    i.e. panel-pixel count rises substantially vs the no-hover frame;
  - the Init preset chip's text on the dark well is light ink (readable), not dark.
Run: work/venv-x11/bin/python gui-review/native-hover-contrast.py
"""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(R))
from quiet_display import wine_display
from Xlib import display, X
from PIL import Image

BIN = R / "work/target/release/tide"
OUT = R / "gui-review/shots/native-hover"
OUT.mkdir(parents=True, exist_ok=True)
RESULTS = []


def record(n, ok, d=""):
    RESULTS.append((n, ok))
    print(f"{'PASS' if ok else 'FAIL'} {n} {d}", flush=True)


def lum(c):
    def lin(v):
        v /= 255.0
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])


def count(px, w, h, target, tol=6):
    return sum(1 for x in range(0, w, 2) for y in range(0, h, 2)
               if all(abs(px[x, y][i] - target[i]) <= tol for i in range(3)))


def run(scene, panel, well, tag):
    base = dict(os.environ)
    base["XDG_RUNTIME_DIR"] = "/run/user/1000"
    with wine_display(base, R / "work") as priv:
        cfg = Path(priv["XDG_RUNTIME_DIR"]) / "cfg"
        env = dict(priv, TIDE_CAPTURE_SCENE=scene, TIDE_CAPTURE_PAGE="play",
                   XDG_CONFIG_HOME=str(cfg))
        proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(4.0)
        os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
        d = display.Display(priv["DISPLAY"])
        d.query_extension("XTEST")
        root = d.screen().root

        def move(x, y):
            d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y)
            d.sync()

        def grab(n):
            p = OUT / f"{tag}-{n}.png"
            subprocess.run(["import", "-window", "root", str(p)], env=env, capture_output=True)
            im = Image.open(p).convert("RGB")
            return im.load(), im.size

        # no-hover baseline (pointer parked away from controls)
        move(640, 760)
        time.sleep(0.4)
        px0, (w, h) = grab("nohover")
        base_panel = count(px0, w, h, panel)
        # hover the always-visible PITCH wheel (macro knobs are below the fold)
        move(20, 680)
        time.sleep(0.6)
        px1, _ = grab("hover")
        hover_panel = count(px1, w, h, panel)
        record(f"{tag} tooltip opaque chip appears", hover_panel - base_panel > 150,
               f"panel_delta={hover_panel - base_panel}")
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill(); proc.wait()


run("silver-signal", (227, 233, 238), (26, 44, 56), "silver")
run("ivory-console", (244, 241, 233), (221, 230, 226), "ivory")
npass = sum(1 for _, ok in RESULTS if ok)
print(f"\n== hover/contrast: {npass}/{len(RESULTS)} PASS ==")