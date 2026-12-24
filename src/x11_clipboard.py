"""Read one explicitly requested X selection, including ICCCM INCR chunks."""
import os
import signal
import sys

signal.alarm(12)
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
target = Gdk.Atom.intern(sys.argv[1], False)
data = clipboard.wait_for_contents(target)
if data is not None and data.get_length() > 0:
    os.set_blocking(1, True)
    sys.stdout.buffer.write(data.get_data())
