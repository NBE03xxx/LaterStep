"""A click inside the client issues a real xdg_toplevel request via GTK."""
import os
import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk


def activate(app):
    window = Gtk.ApplicationWindow(application=app)
    window.set_default_size(480, 320)
    window.set_decorated(False)
    requests = iter((window.maximize, window.minimize, window.unmaximize))
    if os.getenv("LATERSTEP_FULLSCREEN_TEST"):
        enter = window.fullscreen
        if os.getenv("LATERSTEP_FULLSCREEN_TEST") == "dual":
            monitors = window.get_display().get_monitors()
            assert monitors.get_n_items() == 2
            right = max(monitors, key=lambda m: m.get_geometry().x)
            enter = lambda: window.fullscreen_on_monitor(right)
        requests = iter((enter, window.unfullscreen, window.maximize,
                         enter, window.unfullscreen, window.unmaximize))
    click = Gtk.GestureClick()
    click.connect("pressed", lambda *_: next(requests)())
    window.add_controller(click)
    window.present()


app = Gtk.Application(application_id="org.laterstep.WindowStateProbe")
app.connect("activate", activate)
app.run([])
