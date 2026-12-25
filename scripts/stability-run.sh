#!/bin/bash
set -euo pipefail
ulimit -c 0
cd "$(dirname "$0")/.."
runtime=$(mktemp -d)
cleanup(){
    if [[ -n ${parent:-} ]]; then
        kill "$parent" 2>/dev/null || true
        wait "$parent" 2>/dev/null || true
    fi
    sleep .5
    rm -rf -- "$runtime"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR="$runtime" HOME="$runtime"
unset XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME XDG_STATE_HOME DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET XAUTHORITY SESSION_MANAGER GNOME_SHELL_SESSION_MODE
if [[ ${1:-laterstep} != gnome && ${1:-laterstep} != gnome-load ]]; then
    base="$PWD/target/auto-weston/usr"
    weston=weston
    lib="$base/lib/$(python3 -c 'import sysconfig; print(sysconfig.get_config_var("MULTIARCH"))')"
    opts=()
    if [[ -x $base/bin/weston ]]; then
        weston="$base/bin/weston"
        opts=("WESTON_MODULE_MAP=headless-backend.so=$lib/libweston-14/headless-backend.so;kiosk-shell.so=$lib/weston/kiosk-shell.so;pixman-renderer.so=$lib/libweston-14/pixman-renderer.so" "LD_LIBRARY_PATH=$lib:$lib/weston")
    fi
    env "${opts[@]}" "$weston" -B headless --no-config --renderer=pixman --width=1280 --height=800 --socket=headless --shell=kiosk-shell.so --idle-time=0 >"$runtime/weston.log" 2>&1 &
    parent=$!
    export WAYLAND_DISPLAY="$runtime/headless"
    for _ in {1..100}; do [[ -S $WAYLAND_DISPLAY ]] && break; sleep .05;done
    [[ -S $WAYLAND_DISPLAY ]] || { tail "$runtime/weston.log"; exit 1; }
fi
# Expand the session address inside the first private bus.
# shellcheck disable=SC2016
dbus-run-session -- bash -c 'export LATERSTEP_TEST_ISOLATED=1 DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"; exec dbus-run-session -- bash scripts/stability.sh "$@"' -- "$@"
