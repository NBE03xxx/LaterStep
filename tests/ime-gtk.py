import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib

def accept(entry):
    if entry.get_text() == "日本語":
        print("日本語", flush=True)
    Gtk.main_quit()

window = Gtk.Window()
window.set_decorated(False)
entry = Gtk.Entry()
entry.connect("activate", accept)
window.add(entry)
window.set_default_size(360, 48)
window.show_all()
entry.grab_focus()
GLib.timeout_add_seconds(12, Gtk.main_quit)
Gtk.main()
