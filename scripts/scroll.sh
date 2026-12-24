#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'for p in ${pids:-}; do kill "$p" 2>/dev/null || true; done; rm -rf -- "$work"' EXIT
if pkg-config --exists Qt6Widgets; then
    g++ -std=c++17 -fPIC tests/scroll.cpp $(pkg-config --cflags --libs Qt6Widgets) -o "$work/qt"
else
    q=target/probes/usr/include/x86_64-linux-gnu/qt6
    g++ -std=c++17 -fPIC -I"$q" -I"$q/QtWidgets" -I"$q/QtCore" -I"$q/QtGui" tests/scroll.cpp \
        -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -o "$work/qt"
fi
export XDG_CONFIG_HOME=$work XDG_CACHE_HOME=$work
for toolkit in ${TOOLKITS:-gtk qt}; do
    log=$work/$toolkit.log
    vblank_mode=0 LATERSTEP_SMOKE=1 LATERSTEP_SCROLL_TEST=$toolkit timeout -k 2 30s target/laterstep-smoke >"$log" &
    server=$!
    pids=$server
    for _ in {1..100}; do grep -q '^WAYLAND_DISPLAY=' "$log" && break; sleep .05; done
    socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$log")
    [[ $socket == laterstep-* ]]
    if [[ $toolkit == gtk ]]; then
        WAYLAND_DISPLAY="$socket" GDK_BACKEND=wayland GSK_RENDERER=cairo /usr/bin/python3 tests/scroll.py >"$log.client" &
    else
        QT_QPA_PLATFORMTHEME=${QT_TEST_THEME:-generic} WAYLAND_DISPLAY="$socket" QT_QPA_PLATFORM=wayland "$work/qt" >"$log.client" &
    fi
    pids="$server $!"
    result=0
    wait "$server" || result=$?
    cat "$log" "$log.client"
    [[ $result == 0 ]]
    grep -q '^SELECT' "$log.client"
    if [[ $toolkit == gtk ]]; then
        grep -qx "SCROLL 0.0 1.0" "$log.client"
        grep -qx "SCROLL -1.0 0.0" "$log.client"
        grep -qx "SCROLL 3.0 6.0" "$log.client"
        grep -qx "STOP" "$log.client"
    else
        grep -qx "SCROLL 0 -120" "$log.client"
        grep -qx "SCROLL 120 0" "$log.client"
    fi
    grep -q '^PASS popup' "$log"
    pids=
done
