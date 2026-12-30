"""Shared frame and choice controls for LaterStep settings."""

import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GObject, Pango, Gdk, GLib, Gio


def open_help_topic(button, topic):
    try:
        # Never send browser output to the private settings protocol.
        Gio.Subprocess.new(["/usr/bin/laterstep-help", topic],
                           Gio.SubprocessFlags.STDOUT_SILENCE)
    except GLib.Error:
        button.set_tooltip_text(tr("ヘルプを開けませんでした"))


def help_button(window, get_topic):
    button = Gtk.Button(label=tr("ヘルプ"))
    button.set_tooltip_text("F1")

    def on_key(controller, key, code, state):
        if key != Gdk.KEY_F1 or state & Gtk.accelerator_get_default_mod_mask():
            return False
        open_help_topic(button, get_topic())
        return True

    keys = Gtk.EventControllerKey()
    keys.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
    keys.connect("key-pressed", on_key)
    window.add_controller(keys)
    button.connect("clicked", lambda *_: open_help_topic(button, get_topic()))
    return button


def use_settings_frame(window):
    window.set_decorated(False)
    window.add_css_class("laterstep-settings-frame")
    provider = Gtk.CssProvider()
    provider.load_from_data(b"""
        window.laterstep-settings-frame {
            border-radius: 0;
            border: none;
            box-shadow: none;
        }
    """)
    # A user theme can round the background even on undecorated windows.
    Gtk.StyleContext.add_provider_for_display(
        window.get_display(), provider, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)


class SettingsChoice(Gtk.DropDown):
    """Keep stable configuration keys separate from the translated titles."""
    __gsignals__ = {"changed": (GObject.SignalFlags.RUN_LAST, None, ())}

    def __init__(self, max_chars=None, **kwargs):
        self.keys = []
        super().__init__(model=Gtk.StringList(), **kwargs)
        if max_chars:
            factory = Gtk.SignalListItemFactory()
            factory.connect("setup", lambda _, item: item.set_child(Gtk.Label(
                xalign=0, ellipsize=Pango.EllipsizeMode.END, max_width_chars=max_chars)))
            factory.connect("bind", lambda _, item: item.get_child().set_text(item.get_item().get_string()))
            self.set_factory(factory)
        self.selection_handler = self.connect("notify::selected", lambda *_: self.emit("changed"))

    def append(self, key, title):
        self.keys.append(key)
        self.get_model().append(title)

    def replace_options(self, options, preferred=None):
        # DropDown selects the first entry automatically. Notify dependent
        # lists once, after all entries and the final selection are ready.
        with self.handler_block(self.selection_handler):
            self.keys = list(options)
            self.set_model(Gtk.StringList.new(list(options.values())))
            self.set_active_id(preferred)
        self.emit("changed")

    def append_text(self, title):
        self.append(str(len(self.keys)), title)

    def get_active(self):
        return self.get_selected() if self.get_selected_item() else -1

    def set_active(self, index):
        self.set_selected(index)

    def get_active_id(self):
        index = self.get_selected()
        return self.keys[index] if index < len(self.keys) else None

    def set_active_id(self, key):
        if key not in self.keys:
            return False
        self.set_selected(self.keys.index(key))
        return True
