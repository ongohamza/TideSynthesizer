"""Verify XTEST pointer delivery and nav-click effect on the native iced window."""
import ctypes
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path("/home/zephyradmin/Desktop/Tide")
sys.path.insert(0, str(R))
sys.path.insert(0, str(R / "gui-review"))
from quiet_display import wine_display
from xtest import Xtest
from PIL import Image, ImageChops

BIN = R / "work/target/release/tide"
base = dict(os.environ)
base["XDG_RUNTIME_DIR"] = "/run/user/1000"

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
    print("app alive:", proc.poll() is None, flush=True)

    xt = Xtest(priv["DISPLAY"], priv["XAUTHORITY"])
    print("xtest connected", flush=True)

    # Verify pointer moves via XQueryPointer
    x11 = xt.x11
    x11.XQueryPointer.restype = ctypes.c_int
    x11.XQueryPointer.argtypes = [
        ctypes.c_void_p, ctypes.c_void_p,
        ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(ctypes.c_void_p),
        ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int),
        ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int),
        ctypes.POINTER(ctypes.c_uint),
    ]
    x11.XDefaultRootWindow.restype = ctypes.c_void_p
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    root = x11.XDefaultRootWindow(xt.dpy)
    wr = ctypes.c_void_p()  # root_return
    cw = ctypes.c_void_p()  # child_return
    rx, ry, wx, wy = (ctypes.c_int() for _ in range(4))
    mask = ctypes.c_uint()

    def pointer():
        ok = x11.XQueryPointer(xt.dpy, root, ctypes.byref(wr), ctypes.byref(cw),
                               ctypes.byref(rx), ctypes.byref(ry),
                               ctypes.byref(wx), ctypes.byref(wy), ctypes.byref(mask))
        return ok, rx.value, ry.value

    ok, px, py = pointer()
    print("pointer before:", ok, px, py, flush=True)
    xt.move(640, 400)
    time.sleep(0.1)
    ok, px, py = pointer()
    print("pointer after move(640,400):", ok, px, py, flush=True)

    def grab(name):
        f = Path(f"/tmp/p5-xt-{name}.png")
        subprocess.run(["import", "-window", "root", str(f)], env=env,
                       capture_output=True, timeout=15)
        return f

    f0 = grab("0-play")
    print("captured play", f0.stat().st_size, flush=True)

    # Click SYNTH nav
    xt.click(124, 106)
    time.sleep(0.8)
    f1 = grab("1-synth")
    print("captured synth", f1.stat().st_size, flush=True)

    a = Image.open(f0).convert("RGB")
    b = Image.open(f1).convert("RGB")
    bbox = ImageChops.difference(a, b).getbbox()
    print("play vs synth bbox:", bbox, flush=True)

    # Sample nav row to locate buttons
    for x in range(20, 400, 10):
        p = b.getpixel((x, 106))
        if p != (18, 25, 41):
            print(f"  nav px ({x},106): {p}", flush=True)

    if proc.poll() is None:
        proc.terminate()
    try:
        proc.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()