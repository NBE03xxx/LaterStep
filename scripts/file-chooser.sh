#!/bin/bash
# Run the session's GTK portal backend on a private bus inside LaterStep.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; wait "$server" || true; fi; cat "$work/log"; rm -rf -- "$work"' EXIT
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
export XDG_RUNTIME_DIR=$work HOME=$work XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data XDG_CACHE_HOME=$work/cache
unset DISPLAY XAUTHORITY
export GIO_USE_VFS=local
export XDG_CURRENT_DESKTOP=LaterStep GSETTINGS_BACKEND=memory GDK_BACKEND=wayland
mkdir -p "$XDG_CONFIG_HOME/xdg-desktop-portal"
cp packaging/laterstep-portals.conf "$XDG_CONFIG_HOME/xdg-desktop-portal/"
LATERSTEP_SMOKE=1 LATERSTEP_CSD_TEST=1 LATERSTEP_CHOOSER_TEST=1 timeout -k 2 25 target/laterstep-smoke >"$work/log" 2>&1 &
server=$!
for _ in {1..100}; do grep -q '^WAYLAND_DISPLAY=' "$work/log" && break; sleep .05; done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
[[ $socket =~ ^laterstep-[0-9]+$ ]]
export WAYLAND_DISPLAY=$socket
timeout -k 2 20 dbus-run-session -- /usr/bin/python3 tests/file_chooser.py
