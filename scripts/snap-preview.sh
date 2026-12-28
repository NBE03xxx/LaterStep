#!/bin/bash
# Three small GTK windows in a nested desktop or on a dedicated text VT with disposable settings.
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-nested}
args=()
if [[ $mode == drm ]]; then
    [[ $(tty) =~ ^/dev/tty[0-9]+$ && -z ${DISPLAY-}${WAYLAND_DISPLAY-}${WAYLAND_SOCKET-} && $EUID != 0 ]] ||
        { echo 'Log in on a dedicated text VT first.' >&2; exit 1; }
    lib="$PWD/target/kms-deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
    if [[ -f $lib/pkgconfig/libseat.pc ]]; then
        export LIBRARY_PATH="$lib" LD_LIBRARY_PATH="$lib" PKG_CONFIG_PATH="$lib/pkgconfig"
    fi
    args=(--drm)
elif [[ $mode != nested || -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
    echo 'Run this script in a desktop terminal, or use drm on a text VT.' >&2
    exit 1
fi
if [[ ${2:-} != isolated ]]; then
    if [[ $mode == drm ]]; then
        cargo build --locked --quiet --features kms
    else
        cargo build --locked --quiet
    fi
    exec dbus-run-session -- bash scripts/snap-preview.sh "$mode" isolated
fi
work=$(mktemp -d)
pids=()
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait || true
    rm -rf -- "$work"
}
trap cleanup EXIT
unset LATERSTEP_SESSION LATERSTEP_TRAY IBUS_ADDRESS IBUS_ADDRESS_FILE LATERSTEP_SCALE LATERSTEP_SCALES
export XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}"
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" GSETTINGS_BACKEND=memory
if [[ $mode == drm ]]; then
    exec 3<&0
    timeout -k 5 180 target/debug/laterstep "${args[@]}" <&3 >"$work/log" 2>&1 &
else
    target/debug/laterstep >"$work/log" 2>&1 &
fi
server=$!
pids+=("$server")
for _ in {1..150}; do
    grep -q '^WAYLAND_DISPLAY=' "$work/log" && break
    kill -0 "$server" 2>/dev/null || break
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
if [[ ! $socket =~ ^laterstep-[0-9]+$ ]]; then
    tail -12 "$work/log"
    exit 1
fi
unset WAYLAND_SOCKET DISPLAY
export WAYLAND_DISPLAY="$socket" GDK_BACKEND=wayland GSK_RENDERER=cairo
/usr/bin/python3 -I - <<'PY' &
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

def activate(app):
    for number in range(1, 4):
        win = Gtk.ApplicationWindow(application=app, title=f"LaterStep  {number}")
        win.set_default_size(460, 300)
        win.set_titlebar(Gtk.HeaderBar())
        win.set_child(Gtk.Label(label=f'<span size="36000">{number}</span>', use_markup=True))
        win.present()

app = Gtk.Application(application_id="org.laterstep.SnapPreview")
app.connect("activate", activate)
app.run([])
PY
pids+=("$!")
if [[ $mode == drm ]]; then
    echo 'Push up at the top center. Ctrl+Alt+Esc exits. Timeout 180s.'
else
    echo 'Pause at the top center. Close all three windows or press Ctrl+C here to finish.'
fi
wait -n || [[ $? == 124 ]]
