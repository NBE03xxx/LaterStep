import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk


def pressed(gesture, count, x, y):
    surface = window.get_surface()
    surface.begin_resize(Gdk.SurfaceEdge.SOUTH_EAST, gesture.get_current_event_device(),
                         1, x, y, gesture.get_current_event_time())


app = Gtk.Application(application_id="org.laterstep.ResizeProbe")
def activate(app):
    global window
    window = Gtk.ApplicationWindow(application=app)
    window.set_decorated(False)
    window.set_size_request(320, 240)
    window.set_default_size(400, 300)
    click = Gtk.GestureClick()
    click.connect("pressed", pressed)
    window.add_controller(click)
    window.present()


app.connect("activate", activate)
app.run([])
