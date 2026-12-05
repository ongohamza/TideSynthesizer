"""XTEST pointer helper for native GUI capture scripts (private Xvfb).

Synthesizes motion + button events through libXtst so the onscreen keyboard,
pills and settings controls can be exercised without xdotool.
"""
import ctypes
import os
import time


class Xtest:
    def __init__(self, display: str, xauthority: str | None = None):
        self.x11 = ctypes.CDLL("libX11.so.6")
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        if xauthority:
            os.environ.setdefault("XAUTHORITY", xauthority)
        self.xt = ctypes.CDLL("libXtst.so.6")
        self.xt.XTestFakeButtonEvent.restype = ctypes.c_int
        self.xt.XTestFakeButtonEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xt.XTestFakeMotionEvent.restype = ctypes.c_int
        self.xt.XTestFakeMotionEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.dpy = self.x11.XOpenDisplay(display.encode())
        if not self.dpy:
            raise RuntimeError(f"XOpenDisplay({display}) failed")

    def move(self, x: int, y: int):
        self.xt.XTestFakeMotionEvent(self.dpy, -1, x, y, 0)

    def press(self, button: int = 1):
        self.xt.XTestFakeButtonEvent(self.dpy, button, 1, 0)

    def release(self, button: int = 1):
        self.xt.XTestFakeButtonEvent(self.dpy, button, 0, 0)

    def click(self, x: int, y: int, hold: float = 0.08):
        self.move(x, y)
        time.sleep(0.03)
        self.press()
        time.sleep(hold)
        self.release()

    def hold(self, x: int, y: int, seconds: float):
        self.move(x, y)
        time.sleep(0.03)
        self.press()
        time.sleep(seconds)
        self.release()