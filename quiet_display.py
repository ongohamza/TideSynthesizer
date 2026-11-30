"""Private X11 display and notification environment for Tide's Wine test prefix."""
from contextlib import contextmanager
import os
from pathlib import Path
import secrets
import select
import shutil
import subprocess
import tempfile


@contextmanager
def wine_display(environment, cache):
    server = shutil.which("Xvfb") or str(cache / "tide-xvfb/usr/bin/Xvfb")
    if not os.access(server, os.X_OK):
        raise RuntimeError("Tide's private display requires Xvfb (Arch package xorg-server-xvfb).")
    with tempfile.TemporaryDirectory(prefix="tide-display-") as temp:
        auth = Path(temp) / "Xauthority"
        auth.touch(mode=0o600)
        private = dict(environment, XAUTHORITY=str(auth), XDG_RUNTIME_DIR=temp,
                       DBUS_SESSION_BUS_ADDRESS=f"unix:path={temp}/no-session-bus",
                       XDG_SESSION_TYPE="x11")
        for key in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DBUS_STARTER_ADDRESS",
                    "AT_SPI_BUS_ADDRESS", "DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN"):
            private.pop(key, None)

        cookie = secrets.token_hex(16)
        def authorize(display):
            subprocess.run(["xauth", "-q", "source", "-"], input=f"add {display} . {cookie}\n",
                           text=True, env=private, check=True)

        # Xvfb reads the cookie at startup. Add its allocated display number for Xlib clients below.
        authorize(":0")
        with tempfile.TemporaryFile() as errors:
            reader, writer = os.pipe()
            try:
                proc = subprocess.Popen([server, "-displayfd", str(writer), "-auth", str(auth),
                                         "-nolisten", "tcp", "-screen", "0", "1280x800x24", "-noreset"],
                                        pass_fds=(writer,), env=private, stderr=errors)
            except BaseException:
                os.close(reader)
                raise
            finally:
                os.close(writer)
            try:
                with os.fdopen(reader, "rb") as ready:
                    data = ready.readline().strip() if select.select([ready], [], [], 10)[0] else b""
                if not data.isdigit():
                    errors.seek(0)
                    raise RuntimeError("Private X display failed to start: " + errors.read().decode(errors="replace"))
                display = ":" + data.decode("ascii")
                authorize(display)
                private["DISPLAY"] = display
                yield private
            finally:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
