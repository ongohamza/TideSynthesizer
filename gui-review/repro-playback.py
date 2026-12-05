"""Reproduce the project's playback gate (checks/playback.c) under Wine + private Xvfb.

Usage: python3 gui-review/repro-playback.py <plugin.dll-or-clap>
Keeps the inherited failure as PRE-EXISTING FAIL; does not fix anything.
"""
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(ROOT))
from quiet_display import wine_display  # noqa: E402

plugin = Path(sys.argv[1]).resolve()
probe = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "work/playback.exe"
winpath = "Z:" + str(plugin).replace("/", "\\")
probepath = "Z:" + str(probe).replace("/", "\\")
env = dict(
    os.environ,
    WINEPREFIX=str(ROOT / "work/wine-test"),
    WINEDEBUG="-all",
    WGPU_BACKEND="vulkan",
)
with wine_display(env, ROOT / "work") as private:
    proc = subprocess.run(
        ["/usr/bin/wine", probepath, winpath],
        env=private,
        capture_output=True,
        text=True,
        timeout=300,
    )
    out = proc.stdout + proc.stderr
    print(out[-4000:])
    print(f"EXIT={proc.returncode}")