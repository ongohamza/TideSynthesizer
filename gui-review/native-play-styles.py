"""Native Play-page screenshots for the four visualizer styles under a private Xvfb.

Uses the project's private display helper (quiet_display.py) and ImageMagick's
`import -window root`. The standalone binary reads TIDE_CAPTURE_SCENE /
TIDE_CAPTURE_PAGE / TIDE_CAPTURE_STYLE at boot (editor::Panel::apply_capture_env,
standalone builds). Captures one window per style at the preferred 1280x800 and
the small minimum 960x600 bounds is handled by the window itself; here we grab
the root at the display's native 1280x800.
"""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(R))
from quiet_display import wine_display

BIN = R / "work/target/release/tide"
OUT = R / "gui-review/shots/native-play"
OUT.mkdir(parents=True, exist_ok=True)

SCENE = "midnight-matrix"
STYLES = [
    "spectral-flow",
    "fragment-field",
    "signal-lab",
    "aurora-rings",
]
# Deterministic development fixture (labelled; never a live fallback).
FIXTURE = os.environ.get("TIDE_FIXTURE", "sine")

base = dict(os.environ)
# Isolate appearance prefs so a stale saved theme/visualizer cannot override the
# capture env (load_appearance runs before apply_capture_env).
import tempfile

_pref = tempfile.TemporaryDirectory(prefix="tide-prefs-")
base["XDG_CONFIG_HOME"] = _pref.name

for style in STYLES:
    with wine_display(base, R / "work") as priv:
        env = dict(
            priv,
            XDG_CONFIG_HOME=_pref.name,
            TIDE_CAPTURE_SCENE=SCENE,
            TIDE_CAPTURE_PAGE="play",
            TIDE_CAPTURE_STYLE=style,
            TIDE_CAPTURE_FIXTURE=FIXTURE,
        )
        proc = subprocess.Popen(
            [str(BIN)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        time.sleep(4.0)
        shot = OUT / f"{SCENE}-play-{style}-{FIXTURE}.png"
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
        print(f"{style}: grab={grab.returncode} bytes={size}")