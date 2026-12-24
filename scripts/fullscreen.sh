#!/bin/bash
# Test real client requests on an isolated nested display.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'for p in ${pids:-}; do kill "$p" 2>/dev/null || true; done; cat "$work/log"; rm -rf -- "$work"' EXIT
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
export XDG_RUNTIME_DIR=$work
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data XDG_CACHE_HOME=$work/cache
mkdir -p "$XDG_CONFIG_HOME/laterstep"
printf '[Display]\nPanels=always\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
export LATERSTEP_FULLSCREEN_TEST=${2:-gtk} LATERSTEP_OUTPUTS=1
if [[ $LATERSTEP_FULLSCREEN_TEST == dual ]]; then export LATERSTEP_OUTPUTS=2; fi
unset DISPLAY XAUTHORITY
args=()
case ${1:-wayland} in
    x11) args=(--xwayland);;
    wayland) ;;
    *) exit 2;;
esac
LATERSTEP_SMOKE=1 LATERSTEP_CSD_TEST=1 timeout -k 3s 20s target/laterstep-smoke "${args[@]}" >"$work/log" &
server=$!
pids=$server
for _ in {1..120}; do
    if grep -q '^WAYLAND_DISPLAY=' "$work/log" && { [[ ! ${args[*]} ]] || grep -q '^DISPLAY=' "$work/log"; }; then break; fi
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
[[ $socket =~ ^laterstep-[0-9]+$ ]]
export WAYLAND_DISPLAY=$socket GDK_BACKEND=${1:-wayland} GSK_RENDERER=cairo
if [[ $GDK_BACKEND == x11 ]]; then
    display=$(sed -n 's/^DISPLAY=//p' "$work/log")
    [[ $display =~ ^:[0-9]+$ ]]
    export DISPLAY=$display
fi
if [[ $LATERSTEP_FULLSCREEN_TEST == video ]]; then
    cp tests/fullscreen.html "$work/"
    gst-launch-1.0 -q videotestsrc num-buffers=60 ! video/x-raw,width=320,height=180 ! vp8enc deadline=1 ! webmmux ! filesink location="$work/sample.webm"
    "${BROWSER_TEST:-google-chrome}" --ozone-platform="$GDK_BACKEND" --no-first-run --no-default-browser-check --window-size=720,520 --disable-background-networking --disable-gpu --user-data-dir="$work/profile" --app="file://$work/fullscreen.html" &
else
    /usr/bin/python3 tests/window_state.py &
fi
pids="$! $pids"
wait "$server"
grep -q '^PASS fullscreen' "$work/log"
