#!/usr/bin/env python3
"""Regression: all four Play style pills are present and each switches the render.

Clicks each PERFORMANCE style pill and captures; asserts the four renders are
pairwise distinct (no style silently missing / falling back to another).
Run: work/venv-x11/bin/python gui-review/native-style-switch.py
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
OUT = R / "gui-review/shots/native-style-switch"
OUT.mkdir(parents=True, exist_ok=True)
PILLS = [("spectral-flow", 115), ("fragment-field", 185), ("signal-lab", 255), ("aurora-rings", 330)]


def diff(a, b):
    return sum(1 for x in range(220, 1060, 4) for y in range(235, 620, 4)
               if sum(abs(a[x, y][i] - b[x, y][i]) for i in range(3)) > 24)


base = dict(os.environ)
base["XDG_RUNTIME_DIR"] = "/run/user/1000"
with wine_display(base, R / "work") as priv:
    cfg = Path(priv["XDG_RUNTIME_DIR"]) / "cfg"
    env = dict(priv, TIDE_CAPTURE_SCENE="midnight-matrix", TIDE_CAPTURE_PAGE="play",
               XDG_CONFIG_HOME=str(cfg))
    proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(4.0)
    os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
    d = display.Display(priv["DISPLAY"])
    d.query_extension("XTEST")
    root = d.screen().root

    def click(x, y):
        d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y)
        d.sync(); time.sleep(0.04)
        d.xtest_fake_input(X.ButtonPress, detail=1); d.sync()
        time.sleep(0.09)
        d.xtest_fake_input(X.ButtonRelease, detail=1); d.sync()
        time.sleep(0.4)

    frames = {}
    for name, x in PILLS:
        click(x, 202)
        p = OUT / f"{name}.png"
        subprocess.run(["import", "-window", "root", str(p)], env=env, capture_output=True)
        frames[name] = Image.open(p).convert("RGB").load()
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill(); proc.wait()

names = [n for n, _ in PILLS]
ok = True
for i in range(len(names)):
    for j in range(i + 1, len(names)):
        dd = diff(frames[names[i]], frames[names[j]])
        good = dd > 300
        ok &= good
        print(f"{'PASS' if good else 'FAIL'} {names[i]} != {names[j]} diff={dd}")
print(f"\n== style-switch: {'4/4 distinct' if ok else 'FAIL'} ==")