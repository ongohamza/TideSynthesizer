#!/usr/bin/env python3
"""Regression: the Play visualizer never drops to a blank frame (flicker-free).

Burst-captures the visual rect while idle and while moving/hovering the mouse.
Asserts every frame still contains visual structure (no blank collapse) and that
frame-to-frame change within the visual rect is bounded (no full-frame glitch).
Run: work/venv-x11/bin/python gui-review/native-flicker.py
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
OUT = R / "gui-review/shots/native-flicker"
OUT.mkdir(parents=True, exist_ok=True)
BG = (17, 21, 38)


def structure(px):
    return sum(1 for x in range(220, 1060, 4) for y in range(235, 620, 4)
               if max(abs(px[x, y][i] - BG[i]) for i in range(3)) > 40)


def diff(a, b):
    return sum(1 for x in range(220, 1060, 4) for y in range(235, 620, 4)
               if sum(abs(a[x, y][i] - b[x, y][i]) for i in range(3)) > 24)


base = dict(os.environ)
base["XDG_RUNTIME_DIR"] = "/run/user/1000"
with wine_display(base, R / "work") as priv:
    cfg = Path(priv["XDG_RUNTIME_DIR"]) / "cfg"
    env = dict(priv, TIDE_CAPTURE_SCENE="midnight-matrix", TIDE_CAPTURE_PAGE="play",
               TIDE_CAPTURE_STYLE="spectral-flow", XDG_CONFIG_HOME=str(cfg))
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

    def grab():
        p = OUT / "frame.png"
        subprocess.run(["import", "-window", "root", str(p)], env=env, capture_output=True)
        return Image.open(p).convert("RGB").load()

    frames = []
    move(640, 760)
    for _ in range(6):
        frames.append(grab())
        time.sleep(0.09)
    # hover / move across controls while capturing
    for (x, y) in [(40, 555), (110, 555), (180, 555), (640, 300), (40, 555), (640, 760)]:
        move(x, y)
        frames.append(grab())
        time.sleep(0.09)
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill(); proc.wait()

mins = min(structure(f) for f in frames)
maxd = max(diff(frames[i], frames[i + 1]) for i in range(len(frames) - 1))
print(f"min_structure={mins} max_frame_diff={maxd} frames={len(frames)}")
ok_blank = mins > 200
ok_glitch = maxd < 6000
print(f"{'PASS' if ok_blank else 'FAIL'} no blank frame (min_structure={mins})")
print(f"{'PASS' if ok_glitch else 'FAIL'} bounded frame-to-frame change (max={maxd})")
print(f"\n== flicker: {int(ok_blank) + int(ok_glitch)}/2 PASS ==")