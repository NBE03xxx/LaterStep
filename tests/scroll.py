"""Receive real GTK 4 scroll events and a grabbed popover in a nested seat."""
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib

win = Gtk.Window()
win.set_decorated(False)
win.set_default_size(360, 260)
button = Gtk.MenuButton(label="Menu")
popup = Gtk.Popover()
item = Gtk.Button(label="Select")
item.connect("clicked", lambda *_: (print("SELECT", flush=True), popup.popdown()))
popup.set_child(item)
button.set_popover(popup)
win.set_child(button)
scroll = Gtk.EventControllerScroll.new(Gtk.EventControllerScrollFlags.BOTH_AXES)
scroll.connect("scroll", lambda _, x, y: print("SCROLL", x, y, flush=True))
scroll.connect("scroll-end", lambda *_: print("STOP", flush=True))
button.add_controller(scroll)
win.present()
GLib.MainLoop().run()
