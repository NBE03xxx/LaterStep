"""Synthetic full-screen target in the nested desktop."""
import os
import gi
gi.require_version("Gtk","4.0")
from gi.repository import Gtk, Gdk, GLib
window=Gtk.Window(title="LaterStep RDP")
window.set_decorated(False)
window.fullscreen()
label=Gtk.Label(label="LaterStep   •   Click, then press A")
if os.getenv("LS_SESSION_FIXTURE")=="1":
    label.set_label("LaterStep   •   Alt + Shift + F8")
window.set_child(label)
provider=Gtk.CssProvider()
provider.load_from_data(b"window {background:#336699;color:white;font-size:28px;} window.click {background:#cc6633;} window.key {background:#338855;}")
Gtk.StyleContext.add_provider_for_display(window.get_display(),provider,600)
def click(gesture, count, x, y):
    if os.getenv("LS_QUALITY_CHECK") == "1":
        # Only the synthetic fullscreen target is active in this test.
        active = window.has_css_class("click")
        portion = .75 if active else .25
        if (abs(x - window.get_width()*portion) > 3 or
                abs(y - window.get_height()*portion) > 3):
            print("pointer outside test target", flush=True)
            return
        if active:
            window.remove_css_class("click")
            return
    window.add_css_class("click")
    print("fixture=click",flush=True)
def key(ctrl,value,code,state):
    if code==9:
        window.close()
        loop.quit()
    if code==72 and os.getenv("LS_SESSION_FIXTURE")=="1":
        window.remove_css_class("key")
        window.remove_css_class("click")
        label.set_label("LaterStep   •   Alt + Shift + F8")
        return True
    if code==38 and window.has_css_class("click"):
        window.add_css_class("key")
        label.set_label("LaterStep   •   PASS")
        print("fixture=key",flush=True)
    return True
gesture=Gtk.GestureClick()
if os.getenv("LS_SESSION_FIXTURE")=="1":
    gesture.set_button(0)
gesture.connect("pressed",click)
window.add_controller(gesture)
keyboard=Gtk.EventControllerKey()
keyboard.connect("key-pressed",key)
window.add_controller(keyboard)
if os.getenv("LATERSTEP_PORTAL_TEST") == "1" and os.getenv("LATERSTEP_TEST_CHANGES"):
    def change():
        if os.path.exists(os.environ["LATERSTEP_TEST_CHANGES"]):
            if window.has_css_class("key"):
                window.remove_css_class("key")
            else:
                window.add_css_class("key")
        return True
    GLib.timeout_add(250, change)
window.present()
loop=GLib.MainLoop()
loop.run()
