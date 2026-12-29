#!/bin/bash
# Three disposable Wayland windows in a private nested session.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
    echo 'Run this script in a desktop terminal.' >&2
    exit 1
fi
if [[ ${1:-} != isolated ]]; then
    cargo build --locked --quiet
    exec dbus-run-session -- bash scripts/group-preview.sh isolated
fi
work=$(mktemp -d)
pids=()
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait || true
    rm -rf -- "$work"
}
trap cleanup EXIT
unset LATERSTEP_SESSION LATERSTEP_TRAY IBUS_ADDRESS IBUS_ADDRESS_FILE
export XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}"
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" GSETTINGS_BACKEND=memory
mkdir -p "$XDG_CONFIG_HOME/laterstep" "$XDG_DATA_HOME/applications"
printf '[Display]\nGroupMinimized=true\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
cat >"$XDG_DATA_HOME/applications/org.laterstep.GroupPreview.desktop" <<'APP'
[Desktop Entry]
Type=Application
Name=Group Preview
Comment=Three test windows
Comment[ja]=グループ操作の試験用ウィンドウです。
Icon=accessories-text-editor
NoDisplay=true
Exec=/usr/bin/true
APP
cat >"$XDG_CONFIG_HOME/laterstep/pins" <<'PINS'
4 org.laterstep.ControlCenter
4 org.laterstep.GroupPreview
4 org.gnome.Calculator
0 org.gnome.Nautilus
0 org.gnome.Calculator
PINS
target/debug/laterstep >"$work/log" 2>&1 &
pids+=("$!")
for _ in {1..150}; do
    if grep -q '^WAYLAND_DISPLAY=' "$work/log"; then break; fi
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
[[ -n $socket ]] || { tail -12 "$work/log"; exit 1; }
(
export WAYLAND_DISPLAY="$socket" GDK_BACKEND=wayland GSK_RENDERER=cairo
unset WAYLAND_SOCKET DISPLAY
exec /usr/bin/python3 -I - <<'PY'
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, GLib

def minimize(*_):
    for win in app.get_windows():
        win.minimize()
    return False

def activate(app):
    for number in range(1, 4):
        win = Gtk.ApplicationWindow(application=app, title=f"試験 {number}")
        win.set_decorated(False)
        win.set_default_size(360, 160)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=18,
                      halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        box.append(Gtk.Label(label=f"試験ウィンドウ {number} / 3"))
        button = Gtk.Button(label="試験窓をすべて最小化")
        button.connect("clicked", minimize)
        box.append(button)
        win.set_child(box)
        win.present()
    GLib.timeout_add(1200, minimize)

app = Gtk.Application(application_id="org.laterstep.GroupPreview")
app.connect("activate", activate)
app.run([])
PY
) &
pids+=("$!")
echo 'ミキサー下のピンの案内は1行です。下辺のグループを右クリックして窓を選べます。'
echo '終了するときはこの端末で Enter を押してください。'
read -r ignored
