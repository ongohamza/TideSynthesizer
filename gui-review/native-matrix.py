"""Native capture matrix for the prompt-05 visual pass.

Captures, under private Xvfb displays (quiet_display.py) with ImageMagick
`import -window root`:

- FX / MOD / ARP pages and the Appearance / Audio settings panels (one scene).
- The small 960x600 layout (fitted by gui-review/tiny_wm.py, since bare Xvfb
  has no window manager and baseview only sets WM size hints).
- 100 / 125 / 150 / 200 % scaling via Xft.dpi (96/120/144/192) on the private
  display, which is what baseview's X11 backend turns into widget density.
  (iced_baseview's user zoom factor only enlarges the logical viewport, so
  TIDE_CAPTURE_SCALE alone cannot demonstrate density scaling.)
- Reduced-motion Play and source-loss (silent) Play.

The ten SYNTH scene layouts and the four PLAY styles are captured by
native-scene-shots.py and native-play-styles.py (prompt 02/03).

Usage: native-matrix.py [name-filter ...]  (default: all cases)
"""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(R))
sys.path.insert(0, str(R / "gui-review"))
from quiet_display import wine_display
from tiny_wm import TinyWM

BIN = R / "work/target/release/tide"
OUT = R / "gui-review/shots/native-matrix"
OUT.mkdir(parents=True, exist_ok=True)

SCENE = "midnight-matrix"
REAL_XDG = "/run/user/1000"

# (name, extra env, screen, Xft.dpi)
CASES = [
    ("fx", {"TIDE_CAPTURE_PAGE": "fx"}, "1280x800x24", 96),
    ("mod", {"TIDE_CAPTURE_PAGE": "mod"}, "1280x800x24", 96),
    ("arp", {"TIDE_CAPTURE_PAGE": "arp"}, "1280x800x24", 96),
    ("appearance", {"TIDE_CAPTURE_PAGE": "settings"}, "1280x800x24", 96),
    ("audio", {"TIDE_CAPTURE_PAGE": "settings", "TIDE_CAPTURE_AUDIO_FIRST": "1"}, "1280x800x24", 96),
    ("small-960x600", {"TIDE_CAPTURE_PAGE": "synth"}, "960x600x24", 96),
    ("scale-100", {"TIDE_CAPTURE_PAGE": "synth"}, "1280x800x24", 96),
    ("scale-125", {"TIDE_CAPTURE_PAGE": "synth"}, "1600x1000x24", 120),
    ("scale-150", {"TIDE_CAPTURE_PAGE": "synth"}, "1920x1200x24", 144),
    ("scale-200", {"TIDE_CAPTURE_PAGE": "synth"}, "2560x1600x24", 192),
    ("reduced-motion-play", {"TIDE_CAPTURE_PAGE": "play", "TIDE_CAPTURE_REDUCED": "1",
                             "TIDE_CAPTURE_STYLE": "spectral-flow", "TIDE_CAPTURE_FIXTURE": "sine"},
     "1280x800x24", 96),
    ("source-loss-play", {"TIDE_CAPTURE_PAGE": "play", "TIDE_CAPTURE_STYLE": "spectral-flow"},
     "1280x800x24", 96),
]

base = dict(os.environ)
if os.path.isdir(REAL_XDG):
    base["XDG_RUNTIME_DIR"] = REAL_XDG

wanted = sys.argv[1:]
for name, extra, screen, dpi in CASES:
    if wanted and name not in wanted:
        continue
    with wine_display(base, R / "work", screen=screen, xft_dpi=dpi) as priv:
        env = dict(
            priv,
            TIDE_CAPTURE_SCENE=SCENE,
            **extra,
        )
        if os.path.isdir(REAL_XDG):
            env["XDG_RUNTIME_DIR"] = REAL_XDG
        # The small-bounds case needs a window manager to clamp the 1280x800
        # editor window to the 960x600 root; larger screens need no clamping.
        wm = TinyWM(priv["DISPLAY"], priv["XAUTHORITY"]) if screen.startswith("960x") else None
        proc = subprocess.Popen(
            [str(BIN), "--backend", "dummy"],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        time.sleep(4.0)
        shot = OUT / f"{name}.png"
        grab = subprocess.run(
            ["import", "-window", "root", str(shot)], env=env, capture_output=True
        )
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        if wm is not None:
            wm.close()
        size = shot.stat().st_size if shot.exists() else 0
        print(f"{name}: grab={grab.returncode} bytes={size}")