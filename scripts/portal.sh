#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != private ]]; then
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    export WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-wayland-0}
    if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY=$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY; fi
    export XDG_RUNTIME_DIR=$work
    export PIPEWIRE_RUNTIME_DIR=$work PIPEWIRE_REMOTE=pipewire-0
    export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
    export XDG_CURRENT_DESKTOP=LaterStep XDG_DESKTOP_PORTAL_DIR=$PWD/portal
    mkdir -p "$XDG_CONFIG_HOME/laterstep" "$XDG_CONFIG_HOME/xdg-desktop-portal" "$XDG_DATA_HOME/xdg-desktop-portal/portals"
    printf '[Appearance]\nTextScale=125\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    cp portal/laterstep-portals.conf "$XDG_CONFIG_HOME/xdg-desktop-portal/"
    cp portal/laterstep.portal "$XDG_DATA_HOME/xdg-desktop-portal/portals/"
    timeout -k 3 35 dbus-run-session -- bash scripts/portal.sh private
    exit
fi
work=$PIPEWIRE_RUNTIME_DIR
trap 'kill ${pids:-} 2>/dev/null || true; wait || true; cat "$work"/*.log' EXIT
pipewire >"$work/pw.log" 2>&1 &
pids=$!
LATERSTEP_SMOKE=1 LATERSTEP_PORTAL_TEST=1 target/laterstep-smoke --portal Nested-1 >"$work/ls.log" 2>&1 &
server=$!
pids="$pids $server"
for _ in {1..100}; do grep -q WAYLAND_DISPLAY "$work/ls.log" && break; sleep .05; done
grep -q WAYLAND_DISPLAY "$work/ls.log"
/usr/libexec/xdg-desktop-portal >"$work/xdp.log" 2>&1 &
pids="$pids $!"
gdbus wait --session --timeout 10 org.freedesktop.portal.Desktop
/usr/bin/python3 tests/portal.py "$server"
