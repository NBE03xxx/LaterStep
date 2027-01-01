"""Check the actual GTK 3 chooser background, including per-app overrides."""
import sys
import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

settings = Gtk.Settings.get_default()
dialog = Gtk.FileChooserDialog()
found, color = dialog.get_style_context().lookup_color("theme_bg_color")
assert found and (color.red < 0.5) == (sys.argv[1] == "dark"), color.to_string()
assert settings.get_property("gtk-font-name") == "DejaVu Sans 15"
print("PASS", sys.argv[1], settings.get_property("gtk-theme-name"), color.to_string())
