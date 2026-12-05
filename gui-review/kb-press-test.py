"""Verify XTEST keyboard press highlights the onscreen key (python-xlib)."""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(R))
from quiet_display import wine_display
from PIL import Image, ImageChops

BIN = R / "work/target/release/tide"
base = dict(os.environ)
base["XDG_RUNTIME_DIR"] = "/run/user/1000"

# Keyboard geometry (midnight-matrix, 1280x800): canvas x=100..1267, y=641..751.
# White-key-only band is below y~708 (black keys occupy upper 60%).
KB_Y = 720
KEY_XS = [142, 225, 308, 391, 474, 557, 640, 723, 806, 889, 972, 1055, 1138, 1221]

with wine_display(base, R / "work") as priv:
    env = dict(
        priv,
        TIDE_CAPTURE_SCENE="midnight-matrix",
        TIDE_CAPTURE_PAGE="play",
        TIDE_CAPTURE_STYLE="spectral-flow",
        TIDE_CAPTURE_FIXTURE="sine",
    )
    proc = subprocess.Popen(
        [str(BIN), "--backend", "dummy"], env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(4.0)

    from Xlib import display, X
    os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
    d = display.Display(priv["DISPLAY"])
    d.query_extension("XTEST")
    root = d.screen().root

    def grab(name):
        f = Path(f"/tmp/p5-kb-{name}.png")
        subprocess.run(["import", "-window", "root", str(f)], env=env,
                       capture_output=True, timeout=15)
        return f

    def accent_count(im):
        n = 0
        for y in range(641, 752):
            for x in range(100, 1268):
                r, g, b = im.getpixel((x, y))
                if abs(r - 57) < 40 and abs(g - 216) < 40 and abs(b - 255) < 25:
                    n += 1
        return n

    f0 = grab("0-idle")
    im0 = Image.open(f0).convert("RGB")
    print("idle accent in kb:", accent_count(im0), flush=True)

    # Press and hold the first white key (C / midi 48)
    d.xtest_fake_input(X.MotionNotify, root=root.id, x=KEY_XS[0], y=KB_Y)
    d.sync()
    time.sleep(0.05)
    d.xtest_fake_input(X.ButtonPress, detail=1)
    d.sync()
    time.sleep(0.35)
    f1 = grab("1-held")
    im1 = Image.open(f1).convert("RGB")
    print("held accent in kb:", accent_count(im1), flush=True)
    print("held bbox vs idle:", ImageChops.difference(im0, im1).getbbox(), flush=True)

    d.xtest_fake_input(X.ButtonRelease, detail=1)
    d.sync()
    time.sleep(0.5)
    f2 = grab("2-released")
    im2 = Image.open(f2).convert("RGB")
    print("released accent in kb:", accent_count(im2), flush=True)

    if proc.poll() is None:
        proc.terminate()
    try:
        proc.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()