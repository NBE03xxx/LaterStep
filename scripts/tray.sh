#!/bin/bash
# No host watcher or installed autostart entries are used.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CONFIG_DIRS="$work/system"
export XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache"
mkdir -p "$XDG_CONFIG_HOME/"{laterstep,autostart}
cat >"$work/fixture.py" <<'PY'
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("AyatanaAppIndicator3", "0.1")
from gi.repository import Gtk, AyatanaAppIndicator3 as AI

indicator = AI.Indicator.new("laterstep-test", "folder", AI.IndicatorCategory.APPLICATION_STATUS)
menu = Gtk.Menu()
entry = Gtk.MenuItem(label="Exit test")
entry.connect("activate", lambda *_: Gtk.main_quit())
menu.append(entry)
menu.show_all()
indicator.set_menu(menu)
indicator.set_status(AI.IndicatorStatus.ACTIVE)
Gtk.main()
PY
cat >"$XDG_CONFIG_HOME/autostart/laterstep-test.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LaterStep test
OnlyShowIn=LaterStep;
Exec=/usr/bin/python3 "$work/fixture.py"
EOF
unset LATERSTEP_SESSION
export LATERSTEP_TRAY=1 LATERSTEP_TRAY_TEST=1 LATERSTEP_SMOKE=1
timeout 12s dbus-run-session -- target/laterstep-smoke
dbus-run-session -- /usr/bin/python3 -I scripts/tray-protocol.py
dbus-run-session -- /usr/bin/python3 -I scripts/tray-dropbox.py
