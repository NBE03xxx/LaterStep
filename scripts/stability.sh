#!/bin/bash
# One disposable desktop per run. Requires a headless Weston parent for LaterStep.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ ${LATERSTEP_TEST_ISOLATED:-} == 1 ]] || { echo "Use bash scripts/stability-run.sh"; exit 2; }
mode=${1:-laterstep}
seconds=${2:-30}
workload=false
if [[ $mode == load || $mode == gnome-load ]]; then workload=true; fi
[[ $seconds =~ ^[1-9][0-9]*$ ]] || exit 2
if $workload && (( seconds < 60 )); then exit 2; fi
size=${3:-20}
[[ $size == 20 || $size == 100 ]] || exit 2
out=$(mktemp -d target/stability-XXXXXXXX)
echo "$out"
work=$(mktemp -d)
cleanup() {
    for pid in ${client:-} ${server:-}; do
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    done
    rm -rf -- "$work"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR="$work" HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache" XDG_STATE_HOME="$work/state" XDG_DATA_HOME="$work/data"
export GSETTINGS_BACKEND=memory LIBGL_ALWAYS_SOFTWARE=1 GSK_RENDERER=cairo
unset DISPLAY WAYLAND_SOCKET XAUTHORITY LATERSTEP_SESSION LATERSTEP_TRAY LATERSTEP_OUTPUTS LATERSTEP_SCALE
case "$mode" in
    gnome|gnome-load)
        unset WAYLAND_DISPLAY
        socket=gnome-test
        gnome-shell --wayland --headless --virtual-monitor 1280x800 --no-x11 --wayland-display "$socket" >"$out/log" 2>&1 &
        ;;
    laterstep|load|package)
        [[ $WAYLAND_DISPLAY = /* ]]
        socket=laterstep-0
        binary=target/release/laterstep
        if [[ $mode == load && ${LATERSTEP_SOAK:-0} == 1 ]]; then binary=target/laterstep-soak; fi
        if [[ $mode == package ]]; then
            (cd target && sha256sum --quiet -c laterstep-session.deb.sha256)
            dpkg-deb -x target/laterstep-session.deb "$work/package"
            binary="$work/package/usr/libexec/laterstep/laterstep"
        fi
        "$binary" >"$out/log" 2>&1 &
        ;;
    *) exit 2;;
esac
server=$!
for _ in {1..150}; do
    [[ -S "$work/$socket" ]] && break
    kill -0 "$server" || { tail "$out/log"; exit 1; }
    sleep .1
done
[[ -S "$work/$socket" ]] || { tail "$out/log"; exit 1; }
if [[ $mode == gnome || $mode == gnome-load ]];then timeout 12 gdbus wait --session org.gnome.Shell; fi
export WAYLAND_DISPLAY="$socket" GDK_BACKEND=wayland
timeout 15 python3 - <<'PYTHON'
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk

Gtk.init()
monitor = Gdk.Display.get_default().get_monitors().get_item(0)
geometry = monitor.get_geometry()
actual = (geometry.width, geometry.height, monitor.get_scale_factor())
print(*actual)
if actual != (1280, 800, 1):
    raise SystemExit("unexpected output")
PYTHON
sleep 10
if $workload; then
    options=()
    if [[ ${LATERSTEP_RESTART_CLIENT:-0} == 1 ]]; then options+=(--restart); fi
    timeout -k 5 "$seconds" python3 tests/window-load.py "$out" "$seconds" "$size" "${options[@]}" &
    client=$!
fi
result_file="$out/$mode.csv"
if $workload; then result_file="$out/load.csv"; fi
python3 scripts/sample-process.py "$server" --seconds "$seconds" >"$result_file"
if $workload; then
    result=0
    wait "$client" || result=$?
    unset client
    (( result == 0 )) || exit "$result"
fi
tail -2 "$result_file"
