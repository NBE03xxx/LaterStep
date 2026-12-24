"""Offer real local files without reading their contents."""
import gi
import os
import pathlib
import sys
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gtk, Gdk, GLib

win = Gtk.Window()
assert win.get_display().get_name().startswith("laterstep-")
win.set_decorated(False)
win.set_default_size(350, 240)
if os.getenv("REVERSE_DROP"):
    def receive(target, files, x, y):
        if [file.get_path() for file in files.get_files()] != sys.argv[1:]:
            return False
        print("PASS file drop", flush=True)
        return True

    drop = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
    drop.connect("drop", receive)
    win.add_controller(drop)
    win.present()
    GLib.MainLoop().run()
    sys.exit()

win.set_child(Gtk.Label(label="Drag files"))
source = Gtk.DragSource(actions=Gdk.DragAction.COPY)
uris = "".join(pathlib.Path(name).as_uri() + "\r\n" for name in sys.argv[1:])
source.set_content(Gdk.ContentProvider.new_for_bytes("text/uri-list", GLib.Bytes.new(uris.encode())))
win.add_controller(source)
def copy_text():
    if not win.is_active():
        return True
    win.get_clipboard().set("LaterStep 日本語")
    print("ready", flush=True)
    return False

win.present()
GLib.timeout_add(80, copy_text)
GLib.MainLoop().run()
