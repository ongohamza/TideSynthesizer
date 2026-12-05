"""Native scene screenshots: one standalone window per scene under a private Xvfb.

Uses the project's private display helper (quiet_display.py) and ImageMagick's
`import -window root`. The standalone binary reads TIDE_CAPTURE_SCENE /
TIDE_CAPTURE_PAGE at boot (editor::Panel::apply_capture_env, standalone builds).
"""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(R))
from quiet_display import wine_display

BIN = R / "work/target/x86_64-unknown-linux-gnu/release/tide"
OUT = R / "gui-review/shots/native-scenes"
OUT.mkdir(parents=True, exist_ok=True)

SCENES = [
    "graphite-studio",
    "ivory-console",
    "midnight-matrix",
    "amber-instrument",
    "polar-precision",
    "deep-current",
    "copper-rack",
    "violet-performance",
    "slate-workbench",
    "silver-signal",
]

base = dict(os.environ)
for scene in SCENES:
    with wine_display(base, R / "work") as priv:
        env = dict(priv, TIDE_CAPTURE_SCENE=scene, TIDE_CAPTURE_PAGE="synth")
        proc = subprocess.Popen(
            [str(BIN)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        time.sleep(4.0)
        shot = OUT / f"{scene}-synth.png"
        grab = subprocess.run(
            ["import", "-window", "root", str(shot)], env=env, capture_output=True
        )
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        size = shot.stat().st_size if shot.exists() else 0
        print(f"{scene}: grab={grab.returncode} bytes={size}")