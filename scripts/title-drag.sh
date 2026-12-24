#!/bin/bash
# Exercise actual GTK client-side decorations inside the nested compositor.
set -euo pipefail
work=$(mktemp -d)
trap 'for pid in ${pids:-}; do kill "$pid" 2>/dev/null || true; done; cat "$work/log"; rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache" XDG_STATE_HOME="$work/state"
if [[ -n ${LATERSTEP_STATE_TEST:-} ]]; then
    mkdir -p "$XDG_CONFIG_HOME/laterstep"
    printf '[Display]\nPanels=%s\nReveal=%s\n' "${TEST_PANELS:-overlap}" "${TEST_REVEAL:-pressure}" >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
fi
if [[ -n ${LATERSTEP_LEFT_BUTTONS:-} ]]; then
    printf '[Desktop]\nLeft=true\n' >>"$XDG_CONFIG_HOME/laterstep/appearance.ini"
fi
if [[ -n ${LATERSTEP_GEOMETRY_TEST:-} ]]; then
    mkdir -p "$XDG_CONFIG_HOME/laterstep"
    printf 'org.gnome.TextEditor\tNested-1\t215\t107\t740\t530\n' >"$XDG_CONFIG_HOME/laterstep/windows.conf"
fi
export GSETTINGS_BACKEND=memory GDK_BACKEND=wayland GSK_RENDERER=cairo
LATERSTEP_SMOKE=1 LATERSTEP_CSD_TEST=1 timeout -k 3s 12s target/laterstep-smoke >"$work/log" &
server=$!
pids=$server
for i in {1..100}; do
    grep -q '^WAYLAND_DISPLAY=' "$work/log" && break
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
[[ $socket =~ ^laterstep-[0-9]+$ ]]
export WAYLAND_DISPLAY=$socket
case ${1:-editor} in
    editor) gnome-text-editor --standalone & ;;
    gtk-state) /usr/bin/python3 tests/window_state.py & ;;
    gtk-request) /usr/bin/python3 tests/resize.py & ;;
    qt-request) QT_QPA_PLATFORM=wayland target/probes/resize & ;;
    qt) QT_QPA_PLATFORM=wayland LD_LIBRARY_PATH=target/qt/usr/lib/x86_64-linux-gnu target/qt/usr/bin/qt6ct & ;;
    terminal) ptyxis --standalone -- /bin/sleep 15 & ;;
    *) exit 2;;
esac
pids="$! $pids"
wait "$server"
if [[ -n ${LATERSTEP_GEOMETRY_TEST:-} ]]; then
    grep -q "^PASS GTK geometry" "$work/log"
elif [[ -n ${LATERSTEP_SNAP_TEST:-} ]]; then
    grep -q "^PASS snap preview" "$work/log"
elif [[ -n ${LATERSTEP_STATE_TEST:-} ]]; then
    grep -q "^PASS maximize" "$work/log"
elif [[ -n ${LATERSTEP_CLIENT_RESIZE:-} ]]; then
    grep -q '^PASS toolkit resize' "$work/log"
elif [[ -n ${LATERSTEP_RESIZE_TEST:-} ]]; then
    grep -q '^PASS eight resize directions' "$work/log"
else
    grep -q '^PASS client title drag and release' "$work/log"
fi
