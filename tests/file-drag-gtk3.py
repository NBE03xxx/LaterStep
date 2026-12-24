"""X11 file offer from GTK 3 in the disposable file-drop session."""
from pathlib import Path
import sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk, GLib

uris = [Path(arg).as_uri() for arg in sys.argv[1:]]
window = Gtk.Window()
window.set_decorated(False)
window.set_default_size(350, 240)
source = Gtk.EventBox()
window.add(source)
source.drag_source_set(Gdk.ModifierType.BUTTON1_MASK,
                       [Gtk.TargetEntry.new("text/uri-list", 0, 0)], Gdk.DragAction.COPY)
source.connect("drag-data-get", lambda widget, ctx, data, info, time: data.set_uris(uris))
window.show_all()
GLib.timeout_add(250, lambda: print("ready", flush=True))
Gtk.main()
