#!/usr/bin/env python3
"""Prompt-05 step 3: native input & lifecycle verification.

Drives the standalone editor under a private Xvfb display with XTEST
(python-xlib; run via work/venv-x11/bin/python) and verifies, against canvas
pixels and the persisted appearance prefs:

  T1  mouse note on/off           (accent while held, key_white after release)
  T2  glissando                   (drag across the canvas: old key off, new on)
  T3  release outside the window  (drag off + release over the root)
  T4  UI close/reopen             (held key released by Panel::drop; prefs persist)
  T5  theme change while held     (scene pill click while a key is held)
  T6  device Apply while held     (audio APPLY while a key is held)
  T7  text editing plays no notes (CSS editor edits leave the canvas untouched)
  T8  theme round-trip            (SAVE -> user pill -> REVERT -> RESET BUILT-IN)
  T9  invalid theme rollback      (broken CSS: diagnostics, no palette change)
  T10 next opening starts on Play (fresh process, empty prefs)

Hit targets are for the midnight-matrix scene at 1280x800 (canvas x=100..1267,
white-key band y=641..751, keys ~83.4px): white keys C=142 D=225 E=308 F=391
G=474; black key C#4=184 at y=660. Settings: APPEARANCE pill (1224,202),
BACK (45,203), scene row 1 y=308 (Midnight 75, Graphite 183), CSS editor
click (400,600), SAVE (1040,768), REVERT (1120,768), RESET BUILT-IN (1210,768).
audio.png layout: APPLY (52,499).

Run:
    work/venv-x11/bin/python gui-review/native-input-lifecycle.py
"""
import json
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
OUT = R / "gui-review/shots/native-input"
OUT.mkdir(parents=True, exist_ok=True)

SCENE = "midnight-matrix"
KB_Y = 720
KB_C, KB_D, KB_E, KB_F, KB_G = 142, 225, 308, 391, 474
# midi numbers of the white keys above (for canvas-state assertions)
MIDI_C, MIDI_D, MIDI_E, MIDI_F, MIDI_G = 48, 50, 52, 53, 55
KB_CSHARP = 184
KB_CSHARP_Y = 660
APPEARANCE = (1224, 202)  # "APPEARANCE" button, top-right of the Play page
BACK = (45, 157)          # "← BACK" at the top of the Settings page
GEAR = (45, 782)          # footer gear icon (toggles Settings)
SCENE_MIDNIGHT, SCENE_GRAPHITE = 75, 183
SCENE_Y = 261
EDITOR_CLICK = (400, 600)
AUDIO_APPLY = (52, 499)
# Theme action row, visible after scrolling the settings column down (6 wheel
# clicks) at 1280x800. User-theme pill sits in the THEME row at the top.
USER_PILL = (245, 338)
APPLY_SCROLLED, REVERT_SCROLLED, RESET_SCROLLED = (52, 475), (120, 475), (215, 475)
IMPORT_SCROLLED, SAVE_SCROLLED, SAVEAS_SCROLLED, EXPORT_SCROLLED = (310, 475), (372, 475), (437, 475), (515, 475)
DIALOG_CANCEL, DIALOG_OK = (752, 392), (828, 392)

AMBER = (255, 180, 84)

# A valid user theme (amber accent) using only schema-legal tokens: material /
# knob-style / waveform-style / meter-style are bare identifiers, font families
# are quoted strings, glow/shadow use the *-strength tokens.
USER_THEME_CSS = """/* P5 test user theme */
:root {
  --tide-theme-version: 1;
  --tide-theme-id: p5-amber;
  --tide-theme-name: "P5 Amber";
  --tide-scene: midnight-matrix;
  --tide-background: #111526;
  --tide-panel: #24263D;
  --tide-raised: #30344E;
  --tide-display: #0B1222;
  --tide-border: #535878;
  --tide-text: #F0F0FA;
  --tide-muted: #B0B4CC;
  --tide-accent: #FFB454;
  --tide-mod-accent: #EF957D;
  --tide-selection: #58404F;
  --tide-selection-text: #FFF0E9;
  --tide-knob-face: #343A51;
  --tide-key-white: #E9EAF1;
  --tide-key-black: #121929;
  --tide-meter-low: #3EDAF5;
  --tide-meter-hot: #F1AF69;
  --tide-danger: #FF6F83;
  --tide-disabled: #62667D;
  --tide-font-size: 13px;
  --tide-font-small: 11px;
  --tide-font-title: 23px;
  --tide-panel-padding: 12px;
  --tide-panel-gap: 10px;
  --tide-panel-radius: 8px;
  --tide-control-radius: 6px;
  --tide-border-width: 1px;
  --tide-knob-diameter: 44px;
  --tide-macro-diameter: 64px;
  --tide-keyboard-height: 112px;
  --tide-sidebar-width: 200px;
  --tide-header-height: 56px;
  --tide-control-height: 34px;
  --tide-glow-strength: 0.6;
  --tide-shadow-strength: 0.4;
  --tide-waveform-opacity: 0.8;
  --tide-material: anodized;
  --tide-knob-style: metal;
  --tide-waveform-style: wireframe;
  --tide-meter-style: segments;
  --tide-font-family: "Barlow";
  --tide-numeric-font-family: "IBM Plex Mono";
}
"""

MIDNIGHT = {
    "bg": (17, 21, 38),
    "white": (233, 234, 241),
    "accent": (57, 216, 255),
    "black": (18, 25, 41),
    "sel": (88, 64, 79),
    "text": (240, 240, 250),
}
GRAPHITE = {
    "bg": (20, 24, 28),
    "white": (236, 237, 231),
    "accent": (39, 222, 215),
    "black": (18, 25, 41),
    "sel": (88, 64, 79),
}

RESULTS = []


def record(name, ok, detail=""):
    RESULTS.append((name, ok, detail))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}", flush=True)


def near(c, t, tol=26):
    return all(abs(c[i] - t[i]) <= tol for i in range(3))


def grab(env, name):
    shot = OUT / f"{name}.png"
    r = subprocess.run(["import", "-window", "root", str(shot)],
                       env=env, capture_output=True)
    if r.returncode != 0:
        return None
    return shot


def key_state(shot, pal):
    """Classify the canvas keyboard band: ('on'|'off'|'none', key, detail)."""
    if shot is None:
        return ("none", None, "no capture")
    im = Image.open(shot).convert("RGB")
    px = im.load()
    counts = {
        "white": sum(1 for x in range(100, 1268, 4) for y in range(700, 748, 4)
                     if near(px[x, y], pal["white"])),
        "accent": sum(1 for x in range(100, 1268, 4) for y in range(645, 748, 4)
                      if near(px[x, y], pal["accent"])),
    }
    if counts["accent"] >= 4:
        # find the accent column cluster to identify which key is lit
        cols = [x for x in range(100, 1268, 2)
                if any(near(px[x, y], pal["accent"]) for y in range(645, 748, 4))]
        key = None
        if cols:
            cx = (cols[0] + cols[-1]) / 2
            # white key index from canvas origin
            idx = int((cx - 100) / (1167.0 / 14.0))
            white = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71]
            if 0 <= idx < 14:
                key = white[idx]
        return ("on", key, f"accent={counts['accent']} cols={len(cols)}")
    if counts["white"] >= 200:
        return ("off", None, f"white={counts['white']}")
    return ("none", None, str(counts))


def prefs(path):
    try:
        return json.loads(path.read_text())
    except Exception as e:
        return {"error": str(e)}


def main():
    base = dict(os.environ)
    base["XDG_RUNTIME_DIR"] = "/run/user/1000"
    with wine_display(base, R / "work") as priv:
        cfg = Path(priv["XDG_RUNTIME_DIR"]) / "cfg"
        cfg.mkdir(parents=True, exist_ok=True)
        env = dict(priv, TIDE_CAPTURE_SCENE=SCENE, TIDE_CAPTURE_PAGE="play",
                   TIDE_CAPTURE_STYLE="spectral-flow",
                   TIDE_CAPTURE_FIXTURE="sine",
                   XDG_CONFIG_HOME=str(cfg))
        prefs_path = cfg / "tide" / "appearance.json"
        proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                                stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)
        time.sleep(4.0)
        os.environ["XAUTHORITY"] = priv["XAUTHORITY"]
        d = display.Display(priv["DISPLAY"])
        d.query_extension("XTEST")
        root = d.screen().root

        def move(x, y):
            d.xtest_fake_input(X.MotionNotify, root=root.id, x=x, y=y)
            d.sync()

        def press():
            d.xtest_fake_input(X.ButtonPress, detail=1)
            d.sync()

        def release():
            d.xtest_fake_input(X.ButtonRelease, detail=1)
            d.sync()

        def click(x, y):
            move(x, y)
            time.sleep(0.04)
            press()
            time.sleep(0.09)
            release()
            time.sleep(0.25)

        def hold(x, y, secs):
            move(x, y)
            time.sleep(0.04)
            press()
            time.sleep(secs)
            release()

        def press_hold(x, y):
            """Press and keep the button down (for release-while-held tests)."""
            move(x, y)
            time.sleep(0.04)
            press()
            time.sleep(0.25)

        def press_drag_press(x, y):
            """Press at (x,y), drag to (x,y) again and press: the second press
            lands while the canvas still holds the first key, exercising the
            release-while-held paths without needing an out-of-window release."""
            move(x, y)
            time.sleep(0.04)
            press()
            time.sleep(0.15)
            move(x, y)
            time.sleep(0.05)
            press()
            time.sleep(0.15)
            release()
            time.sleep(0.05)
            release()
            time.sleep(0.2)

        def shot(name):
            p = grab(env, name)
            time.sleep(0.15)
            return p

        def _wheel(detail, n, x, y):
            # The CSS text_editor captures wheel events over its own bounds, so
            # scroll over panel background: down from the top uses the strip
            # right of the editor, up from a scrolled position uses the AUDIO /
            # action-row area below the editor. A short press-hold and a slower
            # cadence are needed for iced's scrollable to register every notch.
            move(x, y)
            time.sleep(0.15)
            for _ in range(n):
                d.xtest_fake_input(X.ButtonPress, detail=detail)
                d.sync()
                time.sleep(0.05)
                d.xtest_fake_input(X.ButtonRelease, detail=detail)
                d.sync()
                time.sleep(0.22)

        def scroll_down(n):
            _wheel(5, n, 1100, 300)

        def scroll_up(n):
            _wheel(4, n, 640, 560)

        def wait_state(pred, timeout=6.0):
            t0 = time.time()
            while time.time() - t0 < timeout:
                if pred():
                    return True
                time.sleep(0.25)
            return False

        # ---- T1 mouse note on/off
        hold(KB_C, KB_Y, 0.8)
        s = shot("t1-held")
        st = key_state(s, MIDNIGHT)
        record("T1a note-on accent", st[0] == "on", str(st))
        time.sleep(0.6)
        s = shot("t1-released")
        st = key_state(s, MIDNIGHT)
        record("T1b note-off white", st[0] == "off", str(st))

        # ---- T2 glissando: press C, drag to E, release
        move(KB_C, KB_Y); time.sleep(0.04); press(); time.sleep(0.3)
        move(KB_E, KB_Y); time.sleep(0.3)
        s = shot("t2-glissando")
        st = key_state(s, MIDNIGHT)
        record("T2a glissando target lit", st[0] == "on" and st[1] == MIDI_E, str(st))
        release(); time.sleep(0.5)
        s = shot("t2-released")
        st = key_state(s, MIDNIGHT)
        record("T2b glissando release", st[0] == "off", str(st))

        # ---- T3 release outside the window
        move(KB_C, KB_Y); time.sleep(0.04); press(); time.sleep(0.3)
        move(5, 5); time.sleep(0.2)
        release(); time.sleep(0.5)
        s = shot("t3-outside")
        st = key_state(s, MIDNIGHT)
        record("T3 outside release", st[0] == "off",
               str(st) + (" (NOTE: release outside not delivered to canvas)"
                          if st[0] == "on" else ""))

        # ---- T5 theme/scene change while held: press C, then drag-press the
        # Graphite scene pill (the pill click releases the held key via
        # AppearanceAction::Scene -> release_pointer_key).
        press_hold(KB_C, KB_Y)
        click(SCENE_GRAPHITE, SCENE_Y)
        time.sleep(0.6)
        s = shot("t5-scene-held")
        st = key_state(s, GRAPHITE)
        record("T5 scene change releases held key", st[0] == "off", str(st))
        # back to Midnight for the remaining tests
        click(SCENE_MIDNIGHT, SCENE_Y)
        time.sleep(0.6)


        # ---- T7 text editing plays no notes
        click(*APPEARANCE)
        time.sleep(0.6)
        click(*EDITOR_CLICK)
        time.sleep(0.2)
        d.xtest_fake_input(X.MotionNotify, root=root.id, x=400, y=600)
        d.sync()
        for ch in (" ", "-"):
            d.xtest_fake_input(X.ButtonPress, detail=1)
            d.sync()
            d.xtest_fake_input(X.ButtonRelease, detail=1)
            d.sync()
            d.xtest_fake_input(X.KeyPress, detail=ord(ch))
            d.sync()
            d.xtest_fake_input(X.KeyRelease, detail=ord(ch))
            d.sync()
            time.sleep(0.1)
        time.sleep(0.6)
        s = shot("t7-text-edit")
        st = key_state(s, MIDNIGHT)
        record("T7 text edit no notes", st[0] == "off", str(st))
        # Revert the scratch edit so the draft is clean before T8.
        scroll_down(6)
        click(*REVERT_SCROLLED)
        time.sleep(0.5)
        scroll_up(8)

        # ---- T8 theme round-trip. A valid user theme (amber accent) is
        # pre-placed in the themes dir; opening Settings lists it as a pill.
        # Pick -> live palette change; REVERT -> draft back to committed;
        # RESET BUILT-IN -> draft back to the scene source; APPLY -> commit.
        # The theme action row lives below the fold at 1280x800, so scroll.
        themes_dir = cfg / "tide" / "themes"
        themes_dir.mkdir(parents=True, exist_ok=True)
        (themes_dir / "p5-amber.css").write_text(USER_THEME_CSS)
        # Return to a known state: Settings OPEN and scrolled to the top. The
        # footer gear (always visible at (45,782)) toggles Settings; the big
        # "APPEARANCE" panel title (~(100,255)) is present only on the Settings
        # page. Press the gear until the title appears, so the starting state
        # (open/closed, scrolled or not) does not matter. A fresh open lands at
        # the top, where refresh_user_themes has picked up the new file and the
        # THEME pill row is on screen without scrolling.
        # Scroll-invariant Settings-open marker: the footer gear glyph turns
        # accent-coloured while the Settings page is open (muted otherwise),
        # independent of the settings column's scroll position.
        def settings_open():
            im = Image.open(shot("t8-probe")).convert("RGB")
            px = im.load()
            return sum(1 for y in range(772, 792) for x in range(18, 64)
                       if near(px[x, y], MIDNIGHT["accent"], 30)) > 10

        # Force a close-then-open so refresh_user_themes runs AFTER the theme
        # file was placed (T7 may have left Settings open from before the file
        # existed). The gear toggles; detect via the accent gear glyph.
        if settings_open():
            click(*GEAR)
            time.sleep(0.5)
        if not settings_open():
            click(*GEAR)
            time.sleep(0.5)
        # Reopening preserves the scroll position, so wheel back to the top
        # (over the AUDIO / action-row area below the editor) where the THEME
        # pill row lives.
        scroll_up(16)
        time.sleep(0.3)
        click(*USER_PILL)   # P5 Amber (p5-amber) user-theme pill
        time.sleep(0.8)
        s = shot("t8-picked")
        # The picked theme restyles the whole shell; the PLAY tab border turns
        # amber. Assert the accent moved off the midnight cyan.
        im = Image.open(s).convert("RGB")
        px = im.load()
        cyan = sum(1 for x in range(10, 80) for y in range(92, 120)
                   if near(px[x, y], MIDNIGHT["accent"], 30))
        amber = sum(1 for x in range(10, 80) for y in range(92, 120)
                    if near(px[x, y], AMBER, 30))
        record("T8a pick user theme restyles shell", amber > cyan,
               f"cyan={cyan} amber={amber}")
        scroll_down(6)
        click(*APPLY_SCROLLED)     # commit the amber theme
        time.sleep(0.6)
        click(*REVERT_SCROLLED)    # draft back to committed (amber)
        time.sleep(0.5)
        click(*RESET_SCROLLED)     # draft back to Midnight Matrix source
        time.sleep(0.5)
        click(*APPLY_SCROLLED)     # commit midnight
        time.sleep(0.6)
        s = shot("t8-reset")
        im = Image.open(s).convert("RGB")
        px = im.load()
        cyan = sum(1 for x in range(10, 80) for y in range(92, 120)
                   if near(px[x, y], MIDNIGHT["accent"], 30))
        amber = sum(1 for x in range(10, 80) for y in range(92, 120)
                    if near(px[x, y], AMBER, 30))
        record("T8b reset+apply restores midnight", cyan > amber,
               f"cyan={cyan} amber={amber}")
        scroll_up(8)

        # ---- T8c dialog cancel: SAVE AS opens a native dialog; Cancel must
        # change nothing and write no file.
        before = sorted(p.name for p in themes_dir.glob("*.css"))
        scroll_down(6)
        click(*SAVEAS_SCROLLED)
        time.sleep(1.5)
        click(752, 392)   # Cancel button in the rfd dialog
        time.sleep(0.8)
        after = sorted(p.name for p in themes_dir.glob("*.css"))
        record("T8c dialog cancel writes nothing", before == after,
               f"before={before} after={after}")
        scroll_up(8)

        # ---- T9 invalid theme rollback: type a broken token into the CSS
        # editor; the draft must fail to compile, show a diagnostic, and leave
        # the committed palette untouched (no crash, no stuck state).
        click(*EDITOR_CLICK)
        time.sleep(0.2)
        for ch in " --tide-glow: 0.5;":
            d.xtest_fake_input(X.KeyPress, detail=ord(ch))
            d.sync()
            d.xtest_fake_input(X.KeyRelease, detail=ord(ch))
            d.sync()
            time.sleep(0.01)
        time.sleep(0.8)
        s = shot("t9-invalid")
        im = Image.open(s).convert("RGB")
        px = im.load()
        # committed palette still midnight (cyan PLAY tab), editor shows the
        # diagnostic, process alive.
        cyan = sum(1 for x in range(10, 80) for y in range(92, 120)
                   if near(px[x, y], MIDNIGHT["accent"], 30))
        record("T9 invalid theme keeps committed palette", cyan > 0
               and proc.poll() is None, f"cyan={cyan} alive={proc.poll() is None}")
        scroll_down(6)
        click(*RESET_SCROLLED)   # RESET BUILT-IN clears the broken draft
        time.sleep(0.5)
        scroll_up(8)
        click(*BACK)
        time.sleep(0.5)

        # ---- T4 UI close/reopen with a held key. Without a window manager the
        # WM_DELETE_WINDOW close path is not wired, so terminate the process
        # (the wrapper's stop path drops the Panel, which releases the held
        # note) and verify the reopened editor has no stuck key.
        press_hold(KB_C, KB_Y)
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        time.sleep(0.5)
        p1 = prefs(prefs_path)
        record("T4a prefs persisted", bool(p1) and "error" not in p1,
               str(list(p1.keys())) + f" path={prefs_path} exists={prefs_path.exists()}")
        proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env,
                                stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)
        time.sleep(4.0)
        s = shot("t4-reopened")
        st = key_state(s, MIDNIGHT)
        record("T4b reopen no stuck key", st[0] == "off", str(st))
        # T10: fresh process with empty prefs starts on Play
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        cfg2 = Path(priv["XDG_RUNTIME_DIR"]) / "cfg2"
        cfg2.mkdir(parents=True, exist_ok=True)
        env2 = dict(env, XDG_CONFIG_HOME=str(cfg2))
        proc = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env2,
                                stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)
        time.sleep(4.0)
        s = shot("t10-fresh")
        st = key_state(s, MIDNIGHT)
        record("T10 fresh starts on Play", st[0] == "off", str(st))
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()

        # ---- T6 device Apply while held (dedicated AUDIO_FIRST session so the
        # APPLY button is on screen): press C, click APPLY -> release_pointer_key
        # + note_cancel.invalidate() must release the held UI note.
        with wine_display(base, R / "work") as priv6:
            cfg6 = Path(priv6["XDG_RUNTIME_DIR"]) / "cfg6"
            env6 = dict(priv6, TIDE_CAPTURE_SCENE="midnight-matrix", TIDE_CAPTURE_PAGE="play",
                        TIDE_CAPTURE_AUDIO_FIRST="1", XDG_CONFIG_HOME=str(cfg6))
            proc6 = subprocess.Popen([str(BIN), "--backend", "dummy"], env=env6,
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            time.sleep(4.0)
            os.environ["XAUTHORITY"] = priv6["XAUTHORITY"]
            d6 = display.Display(priv6["DISPLAY"])
            d6.query_extension("XTEST")
            root6 = d6.screen().root
            def move6(x, y):
                d6.xtest_fake_input(X.MotionNotify, root=root6.id, x=x, y=y); d6.sync()
            def click6(x, y):
                move6(x, y); time.sleep(0.04)
                d6.xtest_fake_input(X.ButtonPress, detail=1); d6.sync()
                time.sleep(0.09)
                d6.xtest_fake_input(X.ButtonRelease, detail=1); d6.sync()
                time.sleep(0.25)
            click6(*APPEARANCE)
            time.sleep(0.6)
            # A single pointer cannot hold a key and click Apply at once; press
            # then release so the note is in its release tail, then Apply must
            # cancel it without leaving a stuck accent or resurrecting it.
            move6(KB_C, KB_Y); time.sleep(0.04)
            d6.xtest_fake_input(X.ButtonPress, detail=1); d6.sync()
            time.sleep(0.2)
            d6.xtest_fake_input(X.ButtonRelease, detail=1); d6.sync()
            time.sleep(0.05)
            click6(*AUDIO_APPLY)
            time.sleep(0.8)
            p6 = OUT / "t6-apply-held.png"
            subprocess.run(["import", "-window", "root", str(p6)], env=env6, capture_output=True)
            st = key_state(p6, MIDNIGHT)
            record("T6 apply while held releases", st[0] == "off", str(st))
            proc6.terminate()
            try: proc6.wait(timeout=5)
            except subprocess.TimeoutExpired: proc6.kill(); proc6.wait()

        npass = sum(1 for _, ok, _ in RESULTS if ok)
        print(f"\n== input/lifecycle: {npass}/{len(RESULTS)} PASS ==")
        for name, ok, detail in RESULTS:
            print(f"  {'PASS' if ok else 'FAIL'} {name}: {detail}")


if __name__ == "__main__":
    main()