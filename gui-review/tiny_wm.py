"""Minimal window manager for Tide's private capture displays.

Bare Xvfb has no window manager, so a 1280x800 editor window requested on a
960x600 root simply overflows the screen (baseview creates the window at the
requested size and only sets WM size hints; nothing clamps it). This WM takes
substructure redirection, maps every window with a 1px border, and clamps
ConfigureRequest geometry to the root size so the small-bounds capture matrix
sees a genuinely fitted window.

python-xlib Display objects are not thread-safe, so the event loop runs on its
own thread with its own connection to the same display.

Usage (library):
    from tiny_wm import TinyWM
    wm = TinyWM(display_name, xauthority)
    ... run the app ...
    wm.close()
"""
import threading

import Xlib.display
from Xlib import X


class TinyWM:
    def __init__(self, display_name, xauthority):
        self.display_name = display_name
        self.xauthority = xauthority
        self.running = True
        self.ready = threading.Event()
        self.thread = threading.Thread(target=self._loop, daemon=True)
        self.thread.start()
        if not self.ready.wait(timeout=5):
            raise RuntimeError("TinyWM did not start")

    def _loop(self):
        import os
        os.environ["XAUTHORITY"] = self.xauthority
        d = Xlib.display.Display(self.display_name)
        self.d = d
        root = d.screen().root
        self.root = root
        sw = d.screen().width_in_pixels
        sh = d.screen().height_in_pixels

        def clamp(w, h):
            return max(1, min(w, sw)), max(1, min(h, sh))

        root.change_attributes(event_mask=X.SubstructureRedirectMask | X.SubstructureNotifyMask)
        d.sync()
        self.ready.set()
        while self.running:
            try:
                ev = d.next_event()
            except Exception:
                break
            if ev is None:
                continue
            try:
                if ev.type == X.MapRequest:
                    win = ev.window
                    g = win.get_geometry()
                    cw, ch = clamp(g.width, g.height)
                    win.configure(x=0, y=0, width=cw, height=ch, border_width=1)
                    # With substructure redirection the WM owns mapping: the
                    # window stays unmapped until we map it ourselves.
                    win.map()
                    win.configure(stack_mode=X.Above)
                elif ev.type == X.ConfigureRequest:
                    win = ev.window
                    g = win.get_geometry()
                    cw, ch = clamp(ev.width or g.width, ev.height or g.height)
                    bw = win.get_attributes().border_width
                    win.configure(x=ev.x or 0, y=ev.y or 0, width=cw, height=ch, border_width=bw)
            except Exception:
                pass
            d.sync()
        try:
            root.change_attributes(event_mask=0)
            d.sync()
        except Exception:
            pass

    def close(self):
        self.running = False
        try:
            self.d.close()
        except Exception:
            pass
        self.thread.join(timeout=2)