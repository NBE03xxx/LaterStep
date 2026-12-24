"""Exercise GTK FileChooser without opening or writing user files."""
import os
from pathlib import Path
from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
desktop = "org.freedesktop.portal.Desktop"
responses = {}


def received(conn, sender, path, interface, signal, args):
    responses[path] = args.unpack()


bus.signal_subscribe(desktop, "org.freedesktop.portal.Request", "Response",
                     None, None, 0, received)
assert os.environ["WAYLAND_DISPLAY"].startswith("laterstep-")
assert os.environ["HOME"] == os.environ["XDG_RUNTIME_DIR"]
folder = Path.home() / "sample"
folder.mkdir()
name = "日本語 #1.txt"
for title in ("SaveFile", "OpenFile", "Cancel"):
    method = "OpenFile" if title == "Cancel" else title
    options = {"current_folder": GLib.Variant("ay", bytes(folder) + b"\0")}
    if method == "SaveFile":
        options["current_name"] = GLib.Variant("s", name)
    request = bus.call_sync(
        desktop, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser",
        method, GLib.Variant("(ssa{sv})", ("", "LaterStep-" + title, options)),
        None, 0, 10000, None).unpack()[0]
    while request not in responses:
        GLib.MainContext.default().iteration(True)
    code, result = responses.pop(request)
    if title != "Cancel":
        assert code == 0 and result["uris"] == [(folder / name).as_uri()], (code, result)
        print("PASS", method, "URI", flush=True)
        if method == "SaveFile":
            (folder / name).touch(exist_ok=False)
    else:
        assert code in (1, 2) and not result.get("uris"), (code, result)
        print("PASS Escape returned no URI, response", code, flush=True)
