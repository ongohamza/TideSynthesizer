"""Native standalone audio-settings captures under a private Xvfb.

Runs the standalone binary with explicit backend CLI flags and captures the
Settings page (AUDIO panel backed by the controller seam) plus a Play page.
stderr is captured to prove which backend actually initialized.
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
OUT = R / "gui-review/shots/native-audio"
OUT.mkdir(parents=True, exist_ok=True)

CASES = [
    ("pipe-wire", "settings"),
    ("alsa", "settings"),
    ("dummy", "play"),
]

base = dict(os.environ)
# PipeWire/ALSA need the real session runtime dir for the daemon sockets;
# wine_display isolates XDG_RUNTIME_DIR for dbus, so restore it when present.
real_xdg = "/run/user/1000"
if os.path.isdir(real_xdg):
    base["XDG_RUNTIME_DIR"] = real_xdg

for backend, page in CASES:
    with wine_display(base, R / "work") as priv:
        env = dict(
            priv,
            TIDE_CAPTURE_PAGE=page,
            TIDE_CAPTURE_SCENE="midnight-matrix",
            TIDE_CAPTURE_AUDIO_FIRST="1",
        )
        if os.path.isdir(real_xdg):
            env["XDG_RUNTIME_DIR"] = real_xdg
        proc = subprocess.Popen(
            [str(BIN), "--backend", backend],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
        )
        time.sleep(5.0)
        shot = OUT / f"{backend}-{page}.png"
        grab = subprocess.run(
            ["import", "-window", "root", str(shot)], env=env, capture_output=True
        )
        proc.terminate()
        try:
            _, err = proc.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            _, err = proc.communicate()
        log = OUT / f"{backend}-{page}.log"
        log.write_bytes(err or b"")
        size = shot.stat().st_size if shot.exists() else 0
        print(f"{backend}/{page}: grab={grab.returncode} bytes={size} log={len(err or b'')}")
