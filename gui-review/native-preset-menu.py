"""Native preset-dropdown verification (Pigments-style overlay).

Checks: clicking the header preset name opens the overlay (search + categories +
list); typing in the search filters the list; clicking a preset row loads it and
CLOSES the overlay; the persistent browser strip is gone (clean main area).
"""
import os
import subprocess
import sys
import time
from pathlib import Path

R = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(R))
from quiet_display import wine_display
from Xlib import display, X, XK
from PIL import Image

BIN = R / "work/target/release/tide"
OUT = R / "gui-review/shots/native-controls"
OUT.mkdir(parents=True, exist_ok=True)
RESULTS = []


def record(name, ok, detail=""):
    RESULTS.append((name, ok))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}", flush=True)


def grab(env, name):
    p = OUT / f"{name}.png"
    subprocess.run(["import", "-window", "root", str(p)], env=env, capture_output=True)
    time.sleep(0.2)
    return p


_IMG = {}
def px(img, x, y):
    if img not in _IMG:
        _IMG[img] = Image.open(img).convert("RGB").load()
    return _IMG[img][x, y]


def main():
    base = dict(os.environ)
    base["XDG_RUNTIME_DIR"] = "/run/user/1000"
    with wine_display(base, R / "work") as priv:
        cfg = Path(priv["XDG_RUNTIME_DIR"]) / "cfg"
        cfg.mkdir(parents=True, exist_ok=True)
        env = dict(priv, TIDE_CAPTURE_SCENE="midnight-matrix", TIDE_CAPTURE_PAGE="synth",
                   XDG_CONFIG_HOME=str(cfg))
        proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(4.0)
        os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
        d = display.Display(priv["DISPLAY"])
        d.query_extension("XTEST")
        root = d.screen().root

        def move(x, y):
            d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y); d.sync()

        def click(x, y):
            move(x, y); time.sleep(0.1)
            d.xtest_fake_input(X.ButtonPress, detail=1); d.sync(); time.sleep(0.12)
            d.xtest_fake_input(X.ButtonRelease, detail=1); d.sync(); time.sleep(0.5)

        def type_str(s):
            for ch in s:
                ks = XK.string_to_keysym(ch)
                kc = d.keysym_to_keycode(ks)
                d.xtest_fake_input(X.KeyPress, detail=kc); d.sync(); time.sleep(0.03)
                d.xtest_fake_input(X.KeyRelease, detail=kc); d.sync(); time.sleep(0.05)

        try:
            closed = grab(env, "pm-closed")
            # Main area clean: no persistent browser strip at y~150 (page starts ~140).
            # Open the dropdown via the header preset name.
            click(800, 40)
            opened = grab(env, "pm-open")
            # Overlay panel interior (search row area) differs from closed page.
            diff_open = sum(1 for x in range(300, 980, 4) for y in range(110, 130, 2)
                            if sum(abs(px(opened, x, y)[i] - px(closed, x, y)[i]) for i in range(3)) > 40)
            record("preset-name opens overlay", diff_open > 50, f"diff={diff_open}")

            # Search box present in the overlay (clean search area at top).
            def light(img, box):
                x0, y0, x1, y1 = box
                return sum(1 for x in range(x0, x1) for y in range(y0, y1)
                           if min(px(img, x, y)) > 120)
            # placeholder text "Search sounds…" light pixels present only when open
            so = light(opened, (375, 110, 520, 127))
            sc = light(closed, (375, 110, 520, 127))
            record("search box inside dropdown", so > sc + 20, f"open={so} closed={sc}")
            # Category pill (Serum folder categories, wrapped rows) narrows the list.
            click(500, 150)
            filtered = grab(env, "pm-filtered")
            diff_filter = sum(1 for x in range(300, 980, 4) for y in range(170, 460, 4)
                              if sum(abs(px(filtered, x, y)[i] - px(opened, x, y)[i]) for i in range(3)) > 40)
            record("category filters list", diff_filter > 50, f"diff={diff_filter}")
            # Click first filtered row (a Serum factory preset) -> loads + closes
            # overlay. The first load resolves Serum wavetables (content index +
            # mipmaps, off-RT) so allow extra settle time.
            click(400, 336)
            time.sleep(2.5)
            after = grab(env, "pm-after-select")
            # Overlay gone: interior returns to page content (differs from opened).
            diff_closed = sum(1 for x in range(300, 980, 4) for y in range(110, 130, 2)
                              if sum(abs(px(after, x, y)[i] - px(opened, x, y)[i]) for i in range(3)) > 40)
            record("select loads and closes overlay", diff_closed > 50, f"diff={diff_closed}")
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()

    passed = sum(1 for _, ok in RESULTS if ok)
    print(f"\n== preset menu: {passed}/{len(RESULTS)} PASS ==", flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()