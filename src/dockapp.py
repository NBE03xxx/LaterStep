"""One Xvfb display per DockApp. Only changed RGB frames cross the pipe."""
import os
import select
import subprocess
import sys
import time
from Xlib import X, display, error
from Xlib.ext import xtest


def frames(client):
    server = display.Display()
    root = server.screen().root
    deadline = time.monotonic() + 8
    icon = None
    while client.poll() is None and time.monotonic() < deadline:
        for window in root.query_tree().children:
            try:
                hints = window.get_wm_hints()
                if hints and hints.flags & (1 << 3) and hints.icon_window:
                    icon = hints.icon_window
                    break
            except error.BadWindow:
                pass
        if icon:
            break
        if select.select([sys.stdin.buffer], [], [], 0.1)[0] and not os.read(0, 2):
            return
    if not icon:
        raise RuntimeError("missing WM_HINTS icon window")
    geometry = icon.get_geometry()
    w, h = geometry.width, geometry.height
    if not (1 <= w <= 256 and 1 <= h <= 256 and geometry.depth == 24):
        raise ValueError("unsupported icon size or depth")
    icon.reparent(root, 0, 0)
    icon.configure(border_width=0, stack_mode=X.Above)
    icon.map()
    server.sync()
    previous = None
    while client.poll() is None:
        data = icon.get_image(0, 0, w, h, X.ZPixmap, 0xffffff).data
        if len(data) != 4*w*h:
            raise ValueError("unexpected X image format")
        if data != previous:
            sys.stdout.buffer.write(w.to_bytes(2, "little") + h.to_bytes(2, "little") + data)
            sys.stdout.buffer.flush()
            previous = data
        if select.select([sys.stdin.buffer], [], [], 0.5)[0]:
            event = os.read(0, 2)
            if len(event) != 2:
                break
            x, y = event
            if x < w and y < h:
                xtest.fake_input(server, X.MotionNotify, x=x, y=y)
                xtest.fake_input(server, X.ButtonPress, 1)
                xtest.fake_input(server, X.ButtonRelease, 1)
                server.flush()


if __name__ == "__main__":
    os.environ.pop("WAYLAND_DISPLAY", None)
    os.environ.pop("WAYLAND_SOCKET", None)
    with subprocess.Popen(sys.argv[1:], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL) as child:
        try:
            frames(child)
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(2)
                except subprocess.TimeoutExpired:
                    child.kill()
