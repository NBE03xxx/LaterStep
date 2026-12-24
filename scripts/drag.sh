#!/bin/bash
# Physical title-bar test and disposable English UI test.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
mode=${1:-drm}
page=${2:-}
locale_test=false
if [[ $mode == locale || $mode == locale-nested ]]; then
    locale_test=true
    export LC_ALL=C.UTF-8
    export LATERSTEP_LOCALE_TEST=1
    case "$page" in
        "") unset LATERSTEP_LOCALE_PAGE ;;
        appearance) export LATERSTEP_LOCALE_PAGE=appearance ;;
        *) echo "Usage: bash scripts/drag.sh locale [appearance]" >&2; exit 2 ;;
    esac
fi
if [[ $mode == locale && -n ${DISPLAY-}${WAYLAND_DISPLAY-}${WAYLAND_SOCKET-} ]]; then
    mode=locale-nested
fi
case "$mode" in
    drm|resize|state|edge|placement|locale)
        [[ $(tty) =~ ^/dev/tty[0-9]+$ && -z ${DISPLAY-}${WAYLAND_DISPLAY-}${WAYLAND_SOCKET-} && $EUID != 0 ]] ||
            { echo "Open a normal desktop terminal for the locale test, or log in on a text VT (Ctrl+Alt+F3)." >&2; exit 1; }
        args=(--drm)
        duration=90
        if [[ $mode != drm ]]; then duration=120; fi
        ;;
    nested) args=(); duration=8 ;;
    locale-nested) args=(); duration=180 ;;
    *) exit 2;;
esac
if [[ ! -x target/release/laterstep ]]; then
    echo "Test binary missing: target/release/laterstep. Run bash scripts/build-session.sh first." >&2
    exit 1
fi
if $locale_test; then
    duration=180
else
    for cmd in gnome-text-editor ptyxis; do command -v "$cmd" >/dev/null; done
fi
if [[ -f target/kms-deps/usr/lib/x86_64-linux-gnu/libseat.so.1 ]]; then
    export LD_LIBRARY_PATH="$PWD/target/kms-deps/usr/lib/x86_64-linux-gnu"
fi
mkdir -p target/physical
log=$(mktemp "target/physical/drag-$mode.XXXXXXXX.log")
work=$(mktemp -d)
pids=()
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait || true
    rm -rf -- "$work"
}
trap cleanup EXIT
export XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
export GSETTINGS_BACKEND=memory GSK_RENDERER=cairo LATERSTEP_TRACE_MOVE=1
if $locale_test; then
    mkdir -p "$XDG_CONFIG_HOME/laterstep"
    printf '[Status]\nVolume=true\nBattery=true\nBluetooth=true\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    if [[ $page == appearance ]]; then
        echo 'Opening the Appearance page inside the LaterStep test window.'
    else
        echo 'Open the background menu, then Control Center > Desktop Settings.'
    fi
elif [[ $mode == placement ]]; then
    duration=360
    echo "Alt+drag a group. Esc cancels. Push an edge away from corners."
else
    echo "Drag a title bar or resize a window."
fi
if [[ $mode == locale-nested ]]; then
    echo "Close the LaterStep host window or press Ctrl+C in this terminal. Timeout ${duration}s."
else
    echo "Ctrl+Alt+Esc exits DRM mode. Timeout ${duration}s."
fi
exec 3<&0
timeout -k 5s "${duration}s" target/release/laterstep "${args[@]}" <&3 >"$log" 2>&1 &
server=$!
pids+=("$server")
for _ in {1..150}; do
    grep -q '^WAYLAND_DISPLAY=' "$log" && break
    kill -0 "$server" 2>/dev/null || break
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$log")
if [[ ! $socket =~ ^laterstep-[0-9]+$ ]]; then
    echo "LaterStep did not start. Log: $log" >&2
    tail -12 "$log" >&2
    exit 1
fi
if $locale_test; then
    if ! grep -Fxq 'ui-language=en' "$log"; then
        echo "Expected ui-language=en. See $log."
        exit 1
    fi
    echo "ui-language=en"
    if [[ $page == appearance ]]; then
        for _ in {1..150}; do
            grep -Fxq 'settings-start-page=appearance' "$log" && break
            kill -0 "$server" 2>/dev/null || break
            sleep .05
        done
        if ! grep -Fxq 'settings-start-page=appearance' "$log"; then
            echo "Appearance did not open. Log: $log" >&2
            tail -12 "$log" >&2
            exit 1
        fi
        grep -E '^(settings-ui-language|settings-start-page)=' "$log"
    fi
else
    export WAYLAND_DISPLAY=$socket GDK_BACKEND=wayland
    unset WAYLAND_SOCKET DISPLAY
    gnome-text-editor --standalone >"$work/editor" 2>&1 &
    pids+=("$!")
    sleep 1
    ptyxis --standalone -- /bin/sleep "$((duration + 5))" >"$work/terminal" 2>&1 &
    pids+=("$!")
fi
status=0
wait "$server" || status=$?
pids=("${pids[@]:1}")
echo "exit=$status" >>"$log"
echo "$log"
grep -E '^settings-ui-language=|^settings-start-page=|^attach |^placement=|^panel=|^maximize |^minimize |^cursor |^resize |^move |^exit=|^Error|^DRM restore:' "$log" || true
[[ $status == 0 || $status == 124 ]]
