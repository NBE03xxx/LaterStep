#!/bin/bash
# Test rootful XWayland in its own authenticated local display.
set -euo pipefail
work=$(mktemp -d)
trap 'for pid in ${pids:-}; do kill "$pid" 2>/dev/null || true; done; rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work"
LATERSTEP_STATS=1 target/debug/laterstep >"$work/server" &
pids=$!
for i in {1..100}; do
    grep -q '^WAYLAND_DISPLAY=' "$work/server" && break
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/server")
[[ $socket == laterstep-* ]]
export WAYLAND_DISPLAY="$socket" XAUTHORITY="$work/auth"
unset WAYLAND_SOCKET DISPLAY
touch "$XAUTHORITY"
cookie=$(mcookie)
printf 'add :0 . %s\n' "$cookie" | xauth -q
Xwayland -displayfd 3 -auth "$XAUTHORITY" -nolisten tcp -shm -geometry 720x480 3>"$work/display" &
pids="$! $pids"
for i in {1..100}; do
    grep -q '^[0-9]\+$' "$work/display" && break
    sleep .05
done
number=$(cat "$work/display")
[[ $number =~ ^[0-9]+$ ]]
export DISPLAY=":$number"
printf 'add %s . %s\n' "$DISPLAY" "$cookie" | xauth -q
xmessage -title LaterStep-X11 -geometry 320x120+40+40 "LaterStep X11" &
pids="$! $pids"
for i in {1..50}; do
    if grep -q "^front_buffer=720x480" "$work/server" && xwininfo -name LaterStep-X11 2>/dev/null |grep 'Map State: IsViewable'; then
        xdpyinfo | grep dimensions
        echo 'PASS rootful XWayland'
        exit 0
    fi
    sleep .1
done
exit 1
