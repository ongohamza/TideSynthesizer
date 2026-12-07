#!/usr/bin/env python3
"""Prompt-05 visual-fix verification: real-data response + light-theme legibility.

For each of the four Play styles on a dark (Midnight) and two light (Ivory,
Silver) themes, capture idle and held-key frames from the LIVE output tap (no
fixture) and assert:
  - empty space equals the exact theme background (proves the shader path ran
    and the linear/sRGB fix landed; the Canvas fallback fills `display` instead)
  - the visualizer responds to real audio (idle->held and held frame-to-frame)
  - light themes keep visible ink contrast against the near-white background
  - Aurora rings are circular (aspect-corrected), not stretched ellipses
Extra launches: reduced-motion, animation-pause, Eco vs High ceilings.

Run: work/venv-x11/bin/python gui-review/native-visual-fix.py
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
OUT = R / "gui-review/shots/native-visual-fix"
OUT.mkdir(parents=True, exist_ok=True)

STYLES = ["spectral-flow", "fragment-field", "signal-lab", "aurora-rings"]
SCENES = {
    "midnight-matrix": (17, 21, 38),
    "ivory-console": (233, 230, 221),
    "silver-signal": (203, 211, 218),
}
KB_C, KB_Y = 142, 720
RESULTS = []


def record(name, ok, detail=""):
    RESULTS.append((name, ok, detail))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}", flush=True)


def load(p):
    return Image.open(p).convert("RGB").load()


def diff(a, b):
    n = 0
    for x in range(220, 1060, 4):
        for y in range(235, 620, 4):
            if sum(abs(a[x, y][i] - b[x, y][i]) for i in range(3)) > 24:
                n += 1
    return n


def contrast(px, bg):
    n = 0
    for x in range(220, 1060, 4):
        for y in range(235, 620, 4):
            if max(abs(px[x, y][i] - bg[i]) for i in range(3)) > 40:
                n += 1
    return n


def ring_aspect(px, bg):
    xs, ys = [], []
    # Scan the visualizer body only (above the full-width PLAY divider bar, which
    # would otherwise inflate the bounding-box aspect). The PLAY page now fills the
    # window exactly; the rings sit in the upper visual area.
    for x in range(500, 780, 2):
        for y in range(290, 430, 2):
            if max(abs(px[x, y][i] - bg[i]) for i in range(3)) > 60:
                xs.append(x)
                ys.append(y)
    if not xs:
        return 0.0
    return (max(xs) - min(xs)) / max(1, (max(ys) - min(ys)))


def run_case(env_priv, name, scene, style, extra=None, hold=True):
    env = dict(env_priv, TIDE_CAPTURE_SCENE=scene, TIDE_CAPTURE_PAGE="play",
               TIDE_CAPTURE_STYLE=style, XDG_CONFIG_HOME=str(Path(env_priv["XDG_RUNTIME_DIR"]) / "cfg"))
    if extra:
        env.update(extra)
    proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(4.0)
    os.environ["XAUTHORITY"] = env_priv["XAUTHORITY"]
    d = display.Display(env_priv["DISPLAY"])
    d.query_extension("XTEST")
    root = d.screen().root

    def move(x, y):
        d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y)
        d.sync()

    def grab(tag):
        p = OUT / f"{name}-{tag}.png"
        subprocess.run(["import", "-window", "root", str(p)], env=env, capture_output=True)
        return load(p)

    i0 = grab("idle0")
    time.sleep(0.4)
    i1 = grab("idle1")
    h0 = h1 = None
    if hold:
        move(KB_C, KB_Y)
        time.sleep(0.04)
        d.xtest_fake_input(X.ButtonPress, detail=1)
        d.sync()
        time.sleep(1.0)
        h0 = grab("held0")
        time.sleep(0.5)
        h1 = grab("held1")
        d.xtest_fake_input(X.ButtonRelease, detail=1)
        d.sync()
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
    return i0, i1, h0, h1


def main():
    base = dict(os.environ)
    base["XDG_RUNTIME_DIR"] = "/run/user/1000"
    with wine_display(base, R / "work") as priv:
        normal_diff = 1
        for scene, bg in SCENES.items():
            for style in STYLES:
                name = f"{scene}-{style}"
                i0, i1, h0, h1 = run_case(priv, name, scene, style)
                if scene == "midnight-matrix" and style == "spectral-flow":
                    normal_diff = max(1, diff(h0, h1))
                corner = i0[640, 240]
                ok_bg = all(abs(corner[i] - bg[i]) <= 4 for i in range(3))
                record(f"{name} bg==theme (shader path)", ok_bg, f"corner={corner} want={bg}")
                resp = max(diff(i0, h0), diff(h0, h1))
                record(f"{name} responds to audio", resp > 300, f"resp={resp}")
                vis = contrast(h0, bg)
                record(f"{name} visible contrast", vis > 200, f"ink_px={vis}")
                if style == "aurora-rings" and scene == "midnight-matrix":
                    asp = ring_aspect(i0, bg)
                    record(f"{name} rings circular", 0.75 <= asp <= 1.35, f"aspect={asp:.2f}")
        # Reduced motion: particle flicker frozen, slow ribbons only.
        i0, i1, h0, h1 = run_case(priv, "reduced", "midnight-matrix", "spectral-flow",
                                  extra={"TIDE_CAPTURE_REDUCED": "1"})
        rd = diff(h0, h1)
        record("reduced-motion calmer than normal", rd < 0.6 * normal_diff, f"reduced_diff={rd} normal={normal_diff}")
        # Animation pause: geometry frozen while held.
        i0, i1, h0, h1 = run_case(priv, "paused", "midnight-matrix", "spectral-flow",
                                  extra={"TIDE_CAPTURE_PAUSE": "1"})
        pd = diff(h0, h1)
        record("pause freezes geometry", pd < 0.25 * normal_diff, f"paused_diff={pd} normal={normal_diff}")
        # Quality ceilings must visibly differ.
        e0, e1, eh0, eh1 = run_case(priv, "eco", "midnight-matrix", "spectral-flow",
                                    extra={"TIDE_CAPTURE_QUALITY": "eco"})
        g0, g1, gh0, gh1 = run_case(priv, "high", "midnight-matrix", "spectral-flow",
                                    extra={"TIDE_CAPTURE_QUALITY": "high"})
        qd = diff(eh0, gh0)
        record("Eco != High (ceiling wired)", qd > 300, f"eco_high_diff={qd}")

    npass = sum(1 for _, ok, _ in RESULTS if ok)
    print(f"\n== visual fix: {npass}/{len(RESULTS)} PASS ==")
    for name, ok, detail in RESULTS:
        if not ok:
            print(f"  FAIL {name}: {detail}")


if __name__ == "__main__":
    main()