"""Exercise real Wayland surfaces on the disposable LaterStep display."""
import csv
from pathlib import Path
import subprocess
import sys
import time

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk, GLib

out = Path(sys.argv[1])
seconds = int(sys.argv[2])
start = time.monotonic()
windows = []
painted = set()
# Allow at least 10 seconds for the last batch to settle after closing.
size = int(sys.argv[3]) if len(sys.argv) > 3 else 20
if size not in (20, 100):
    sys.exit("expected 20 or 100 windows")
sizes = [size] * ((seconds - 50) // 10) + [10, 30, 60, 100]
header = ["elapsed_s", "batch", "event", "windows", "drawn"]
if sys.argv[4:] == ["--restart"]:
    # One fresh GTK process per batch. Keep all timestamps on the parent clock.
    with (out / "events.csv").open("w") as f:
        csv.writer(f, lineterminator="\n").writerow(header)
    for i in range(len(sizes)):
        time.sleep(max(0, start + 10 * i - time.monotonic()))
        subprocess.run([sys.executable, *sys.argv[:4], "--child", str(start), str(i)],
                       check=True, timeout=9)
    sys.exit(0)

child = sys.argv[4:5] == ["--child"]
batch = 0
if child:
    start, batch = float(sys.argv[5]), int(sys.argv[6])
    sizes = sizes[:batch + 1]
Gtk.init()
display = Gdk.Display.get_default()
loop = GLib.MainLoop()
events = (out / "events.csv").open("a" if child else "w", buffering=1)
writer = csv.writer(events, lineterminator="\n")
if not child:
    writer.writerow(header)
ready = False


def record(event):
    writer.writerow([round(time.monotonic() - start, 3), batch + 1, event,
                     sizes[batch], len(painted)])


def draw(area, context, width, height, index):
    context.set_source_rgb(0.2, 0.3, 0.45)
    context.paint()
    context.set_source_rgb(1, 1, 1)
    context.move_to(20, 40)
    context.show_text(f"Window {index + 1}")
    painted.add(index)


def tick():
    global batch, ready
    elapsed = time.monotonic() - start - batch * 10
    if elapsed >= 8:
        record("timeout")
        loop.quit()
        return False
    if elapsed < 0:
        return True
    if not windows:
        record("open")
        for i in range(sizes[batch]):
            window = Gtk.Window(title=f"Load {i}")
            window.set_decorated(False)
            window.set_default_size(320, 180)
            area = Gtk.DrawingArea()
            area.set_draw_func(draw, i)
            window.set_child(area)
            windows.append(window)
            window.present()
    if not ready and len(painted) == len(windows):
        display.sync()
        record("draw")
        ready = True
    if ready and elapsed >= 5:
        for window in windows:
            window.destroy()
        display.sync()
        record("close")
        windows.clear()
        painted.clear()
        ready = False
        batch += 1
        if batch == len(sizes):
            loop.quit()
            return False
    return True


GLib.timeout_add(50, tick)
loop.run()
events.close()
if batch != len(sizes):
    sys.exit("incomplete window load")
