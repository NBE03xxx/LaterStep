#!/usr/bin/env bash
# Run only from a dedicated local console. Keep logs away from the scanout.
set -eu
cd "$(dirname "$0")/.."
case "$(tty)" in /dev/tty[0-9]*) ;; *) echo 'Log in on a free text VT first.'; exit 1;; esac
if [[ -n ${DISPLAY-}${WAYLAND_DISPLAY-} || $EUID == 0 ]]; then
    echo 'Use a local text login without DISPLAY or WAYLAND_DISPLAY, as a regular user.'
    exit 1
fi
mode=${1:-gpu}
if [[ $mode == compare ]]; then
    for renderer in pixman gpu; do
        echo "Starting $renderer"
        bash scripts/kms-seat.sh "$renderer"
    done
    exit 0
fi
case "$mode" in gpu|pixman|baseline|vt) ;; *) exit 2;; esac
bin=target/release/laterstep
if [[ $mode == baseline ]]; then bin=target/physical/baseline; fi
if [[ -f target/kms-deps/usr/lib/x86_64-linux-gnu/libseat.so.1 ]]; then
    export LD_LIBRARY_PATH="$PWD/target/kms-deps/usr/lib/x86_64-linux-gnu"
fi
umask 077
mkdir -p target/physical
log=target/physical/$mode.log
if [[ -e $log ]]; then
    cp "$log" "$(mktemp "target/physical/$mode.XXXXXXXX.log")"
fi
export XDG_CONFIG_HOME
XDG_CONFIG_HOME=$(mktemp -d)
trap 'rmdir "$XDG_CONFIG_HOME" 2>/dev/null || true' EXIT
export LATERSTEP_STATS=1 LATERSTEP_LATENCY=1 LATERSTEP_RENDERER=gpu
if [[ $mode == pixman ]]; then export LATERSTEP_RENDERER=pixman; fi
echo "Renderer: $LATERSTEP_RENDERER"
echo "Move the mouse and try the right-click menu. Ctrl+Alt+Esc exits. Timeout 45s."
status=0
timeout -k 5s 45s "$bin" --drm >"$log" 2>&1 || status=$?
echo "exit=$status" >>"$log"
echo "exit=$status log=$log"
tail -5 "$log"
if [[ $status != 0 && $status != 124 ]]; then exit "$status"; fi
if [[ $mode != baseline ]]; then python3 scripts/kms-latency.py "$log"; fi
