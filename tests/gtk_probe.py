"""Check isolated Wayland offers and optional XWayland text transfers."""
import os
import sys
import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk, Gio, GLib

token = os.environ["PROBE_TOKEN"]
mime = "text/plain;charset=utf-8" if os.getenv("PROBE_TEXT") else "application/x-laterstep-" + token
payload = (token + " 日本語").encode()
if os.getenv("PROBE_FILE"):
    mime = os.environ["PROBE_MIME"]
    with open(os.environ["PROBE_FILE"], "rb") as f:
        payload = f.read()
window = Gtk.Window()
window.present()
loop = GLib.MainLoop()
success = False

def received(clipboard, result):
    global success
    stream, fmt = clipboard.read_finish(result)
    buf = bytearray()
    while len(buf) <= len(payload):
        chunk = stream.read_bytes(65536, None).get_data()
        if not chunk:
            break
        buf.extend(chunk)
    if fmt == mime and buf == payload:
        if path := os.getenv("PROBE_SAVE"):
            output = Gio.File.new_for_path(path).create(Gio.FileCreateFlags.PRIVATE, None)
            output.write_all(bytes(buf), None)
            output.close(None)
        success = True
    loop.quit()

def probe():
    display = window.get_display().get_name()
    if not window.is_active() or not display.startswith("laterstep-"):
        loop.quit()
        return False
    monitors = window.get_display().get_monitors()
    count = monitors.get_n_items()
    print(f"GTK outputs={count}", flush=True)
    if "LATERSTEP_OUTPUTS" in os.environ and count != int(os.environ["LATERSTEP_OUTPUTS"]):
        loop.quit()
        return False
    scale = window.get_surface().get_scale()
    expected = os.environ.get("LATERSTEP_SCALE", "auto")
    if expected != "auto" and abs(scale - int(float(expected)*120 + .5)/120) > .001:
        loop.quit()
        return False
    print(f"GTK scale={scale}", flush=True)
    clipboard = window.get_clipboard()
    if os.environ["PROBE"] == "send":
        provider = Gdk.ContentProvider.new_for_bytes(mime, GLib.Bytes.new(payload))
        if clipboard.set_content(provider):
            print("ready", flush=True)
    elif clipboard.get_formats().contain_mime_type(mime):
        clipboard.read_async([mime], 0, None, received)
    else:
        loop.quit()
    return False

GLib.timeout_add(400, probe)
loop.run()
sys.exit(0 if success else 1)
