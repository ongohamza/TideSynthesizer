#!/usr/bin/env python3
"""Native demo video for the prompt-05 polish/verification pass.

Drives the standalone editor under a private Xvfb display with XTEST
(python-xlib; run via work/venv-x11/bin/python): onscreen-keyboard holds,
visualizer-style changes and a live scene change. The root window is captured
continuously with ffmpeg x11grab and encoded to H.264.

Hit targets are for the midnight-matrix scene at 1280x800:
  keyboard white-key band  y=720   (canvas x=100..1267, keys ~83px wide)
  Play PERFORMANCE pills   y=202   (Spectral Flow 147, Fragment 250,
                                    Signal Lab 340, Aurora Rings 433)
  APPEARANCE pill          (1224, 202)
  Settings scene pills     y=308   (row 1: Midnight 75, Graphite 183, ...)
  Settings BACK            (45, 203)

Run:
    work/venv-x11/bin/python gui-review/native-demo-video.py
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

BIN = R / "work/target/release/tide"
OUT = R / "gui-review/shots/native-demo/tide-demo.mp4"
OUT.parent.mkdir(parents=True, exist_ok=True)

SCENE = "midnight-matrix"
FPS = 12
DURATION = 20.0

KB_Y = 720
KB_C, KB_D, KB_E = 142, 225, 308
STYLE_Y = 202
STYLE_FRAGMENT, STYLE_SIGNAL, STYLE_AURORA = 250, 340, 433
APPEARANCE = (1224, 202)
SCENE_Y = 308
SCENE_GRAPHITE = 183

base = dict(os.environ)
base["XDG_RUNTIME_DIR"] = "/run/user/1000"

with wine_display(base, R / "work") as priv:
    env = dict(
        priv,
        TIDE_CAPTURE_SCENE=SCENE,
        TIDE_CAPTURE_PAGE="play",
        TIDE_CAPTURE_STYLE="spectral-flow",
        TIDE_CAPTURE_FIXTURE="sine",
    )
    proc = subprocess.Popen(
        [str(BIN), "--backend", "dummy"], env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(4.0)
    os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
    d = display.Display(priv["DISPLAY"])
    d.query_extension("XTEST")
    root = d.screen().root

    def move(x, y):
        d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y)
        d.sync()

    def press():
        d.xtest_fake_input(X.ButtonPress, detail=1)
        d.sync()

    def release():
        d.xtest_fake_input(X.ButtonRelease, detail=1)
        d.sync()

    def click(x, y):
        move(x, y)
        time.sleep(0.04)
        press()
        time.sleep(0.09)
        release()

    def hold(x, y, secs):
        move(x, y)
        time.sleep(0.04)
        press()
        time.sleep(secs)
        release()

    ff = subprocess.Popen(
        ["ffmpeg", "-y", "-f", "x11grab", "-framerate", str(FPS),
         "-video_size", "1280x800", "-i", priv["DISPLAY"],
         "-t", str(DURATION), "-c:v", "libx264", "-pix_fmt", "yuv420p",
         "-preset", "ultrafast", "-crf", "23", str(OUT)],
        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(1.0)
    t0 = time.time()

    def at(vsec):
        delay = t0 + vsec - time.time()
        if delay > 0:
            time.sleep(delay)

    # Timeline in video seconds (ffmpeg capture starts at video t=0).
    at(1.0);  hold(KB_C, KB_Y, 1.2)          # C held
    at(3.0);  hold(KB_D, KB_Y, 1.2)          # D held
    at(5.0);  hold(KB_E, KB_Y, 1.2)          # E held
    at(7.0);  click(STYLE_FRAGMENT, STYLE_Y)  # -> Fragment Field
    at(9.0);  click(STYLE_SIGNAL, STYLE_Y)    # -> Signal Lab
    at(11.0); click(STYLE_AURORA, STYLE_Y)    # -> Aurora Rings
    at(13.0); click(*APPEARANCE)              # open Settings
    at(14.5); click(SCENE_GRAPHITE, SCENE_Y)  # live scene change
    at(17.0); hold(KB_C, KB_Y, 1.2)           # key on the re-themed page

    try:
        ff.wait(timeout=DURATION + 15)
    except subprocess.TimeoutExpired:
        ff.kill()
        ff.wait()

    rc = ff.returncode
    if proc.poll() is None:
        proc.terminate()
    try:
        proc.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()

    size = OUT.stat().st_size if OUT.exists() else 0
    print(f"ffmpeg rc={rc} out={OUT} size={size}")