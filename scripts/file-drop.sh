#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
gtk3=false
if [[ ${1:-} == from-gtk3 ]]; then
    gtk3=true
    set -- from-x11
fi
work=$(mktemp -d)
trap 'for p in ${pids:-}; do kill "$p" 2>/dev/null || true; done; rm -rf -- "$work"' EXIT
if $gtk3; then
    : # Both clients use GTK.
elif pkg-config --exists Qt6Widgets; then
    g++ -std=c++17 -fPIC tests/file_drop.cpp $(pkg-config --cflags --libs Qt6Widgets) -o "$work/qt"
else
    q=target/probes/usr/include/x86_64-linux-gnu/qt6
    g++ -std=c++17 -fPIC -I"$q" -I"$q/QtWidgets" -I"$q/QtCore" -I"$q/QtGui" tests/file_drop.cpp \
        -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -o "$work/qt"
fi
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
unset DISPLAY XAUTHORITY
export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_RUNTIME_DIR=$work
files=("$work/日本語 #1.txt" "$work/two.txt")
touch "${files[@]}"
mode=files
if [[ ${1:-} == code ]]; then mode=code; fi
vblank_mode=0 LATERSTEP_SMOKE=1 LATERSTEP_TRANSFER_TEST=$mode timeout 24s target/laterstep-smoke >"$work/log" &
server=$!
pids=$server
for i in {1..100}; do grep -q '^WAYLAND_DISPLAY=' "$work/log" && break; sleep .05; done
WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
[[ $WAYLAND_DISPLAY == laterstep-* ]]
gtk=(env GDK_BACKEND=wayland GSK_RENDERER=cairo /usr/bin/python3 tests/file_drag.py)
if [[ ${1:-} == reverse || ${1:-} == from-x11 ]]; then
    source_platform=wayland
    if [[ ${1:-} == from-x11 ]]; then
        DISPLAY=$(sed -n 's/^X11_LISTEN=//p' "$work/log")
        auth=("$work"/laterstep-x11-*/Xauthority)
        [[ $DISPLAY =~ ^:[0-9]+$ && -s ${auth[0]} ]]
        export DISPLAY XAUTHORITY="${auth[0]}"
        source_platform=xcb
    fi
    if $gtk3; then
        GDK_BACKEND=x11 /usr/bin/python3 tests/file-drag-gtk3.py "${files[@]}" >"$work/ready" &
    else
        REVERSE_DROP=1 QT_QPA_PLATFORM=$source_platform "$work/qt" "${files[@]}" >"$work/ready" &
    fi
else
    "${gtk[@]}" "${files[@]}" >"$work/ready" &
fi
pids="$pids $!"
for i in {1..100}; do grep -q '^ready$' "$work/ready" && break; sleep .05; done
grep -q '^ready$' "$work/ready"
export QT_QPA_PLATFORM=wayland
if [[ ${1:-} == x11 || $mode == code ]]; then
    DISPLAY=$(sed -n 's/^X11_LISTEN=//p' "$work/log")
    auth=("$work"/laterstep-x11-*/Xauthority)
    [[ $DISPLAY =~ ^:[0-9]+$ && -s ${auth[0]} ]]
    export DISPLAY XAUTHORITY="${auth[0]}" QT_QPA_PLATFORM=xcb
fi
if [[ $mode == code ]]; then
    mkdir -p "$work/profile/User"
    echo '{"workbench.startupEditor":"none","telemetry.telemetryLevel":"off","update.mode":"none"}' >"$work/profile/User/settings.json"
    touch "$work/before.txt"
    # The isolated test bus has no login keyring. Never use this profile
    # or its password-store option for a normal launch.
    HOME="$work" /usr/share/code/code --ozone-platform=x11 --user-data-dir="$work/profile" --extensions-dir="$work/extensions" --password-store=basic --disable-extensions --skip-welcome --skip-release-notes --disable-gpu --new-window "$work/before.txt" &
elif [[ ${1:-} == reverse || ${1:-} == from-x11 ]]; then
    REVERSE_DROP=1 "${gtk[@]}" "${files[@]}" >"$work/client" &
else
    "$work/qt" "${files[@]}" >"$work/client" &
fi
pids="$pids $!"
wait "$server"
cat "$work/log"
if [[ $mode == code ]]; then
    grep -x 'PASS VS Code file drop' "$work/log"
    grep -Fxq 'LaterStep 日本語' "$work/before.txt"
    echo "PASS GTK to VS Code paste"
    exit
fi
grep -x 'PASS file drop' "$work/client"
