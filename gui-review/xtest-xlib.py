"""XTEST/XSendEvent click test against the native iced window (python-xlib)."""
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

    from Xlib import display, X
    from Xlib.ext import xtest

    os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
    d = display.Display(priv["DISPLAY"])
    root = d.screen().root

    # Ensure XTEST extension methods are registered
    d.query_extension("XTEST")
    has_xtest = hasattr(d, "xtest_fake_input")
    print("xtest_fake_input available:", has_xtest, flush=True)

    def ptr():
        p = root.query_pointer()
        return p.root_x, p.root_y, p.mask

    def grab(name):
        f = Path(f"/tmp/p5-xl2-{name}.png")
        subprocess.run(["import", "-window", "root", str(f)], env=env,
                       capture_output=True, timeout=15)
        return f

    # Find the iced window (largest child of root)
    iced = None
    for c in root.query_tree().children:
        try:
            g = c.get_geometry()
            if g.width >= 1280 and g.height >= 800:
                iced = c
                break
        except Exception:
            pass
    print("iced window:", hex(iced.id) if iced else None, flush=True)

    # Set input focus to the iced window
    if iced:
        try:
            iced.set_input_focus(X.RevertToParent, X.CurrentTime)
            d.sync()
            print("focus set", flush=True)
        except Exception as e:
            print("focus err:", e, flush=True)

    f0 = grab("0-play")

    # --- Attempt 1: XTEST fake_input button ---
    if has_xtest:
        print("ptr before xtest:", ptr(), flush=True)
        d.xtest_fake_input(X.MotionNotify, root=root.id, x=124, y=106)
        d.sync()
        time.sleep(0.1)
        print("ptr after motion:", ptr(), flush=True)
        d.xtest_fake_input(X.ButtonPress, detail=1)
        d.sync()
        time.sleep(0.1)
        print("ptr during press:", ptr(), flush=True)
        d.xtest_fake_input(X.ButtonRelease, detail=1)
        d.sync()
        time.sleep(0.8)
        print("ptr after release:", ptr(), flush=True)

    f1 = grab("1-after-xtest")
    a = Image.open(f0).convert("RGB")
    b = Image.open(f1).convert("RGB")
    print("xtest bbox:", ImageChops.difference(a, b).getbbox(), flush=True)

    # --- Attempt 2: XSendEvent ButtonPress/Release to the iced window ---
    if iced:
        for et, detail in ((X.ButtonPress, 1), (X.ButtonRelease, 1)):
            ev = X.ButtonEvent()
            ev.type = et
            ev.detail = detail
            ev.time = X.CurrentTime
            ev.root = root
            ev.event = iced
            ev.child = X.NONE
            ev.root_x = 124
            ev.root_y = 106
            ev.event_x = 124
            ev.event_y = 106
            ev.state = 0
            ev.same_screen = 1
            iced.send_event(et, event=ev, propagate=True)
        d.sync()
        time.sleep(0.8)
        f2 = grab("2-after-sendevent")
        c = Image.open(f2).convert("RGB")
        print("sendevent bbox (vs xtest):", ImageChops.difference(b, c).getbbox(), flush=True)
        print("sendevent bbox (vs play):", ImageChops.difference(a, c).getbbox(), flush=True)

    if proc.poll() is None:
        proc.terminate()
    try:
        proc.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()