#!/bin/bash
# Never use the login session's bus, PipeWire graph or home for this preview.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
ulimit -c 0
mode=${1:-manual}
case $mode in
    auto|manual) binary=$mode; duration=150 ;;
    rdp|rdp-test|rdp-pair)
        binary=manual
        if [[ $mode == rdp-test ]]; then binary=auto; fi
        duration=900
        export LATERSTEP_RDP_PREVIEW=1 LATERSTEP_OUTPUTS=1 LATERSTEP_SCALE=1
        unset LATERSTEP_SCALES
        ;;
    *) echo 'Usage: bash scripts/remote-preview.sh [manual|auto|rdp|rdp-test]'; exit 2 ;;
esac
if [[ ${2-} != private ]]; then
    if [[ $mode == rdp-test && ( ${LATERSTEP_FIXTURE_X11:-} != 1 || ! -p /dev/stdout ) ]]; then
        echo "Use a private Xvfb display and the regression harness." >&2
        exit 2
    fi
    if [[ $mode == rdp-pair && ( ${LATERSTEP_XVFB_TEST:-} != pair || ! -p /dev/stdout ) ]]; then exit 2; fi
    if [[ $mode == rdp && ! -t 1 ]]; then echo "An interactive terminal is required." >&2; exit 2; fi
    [[ -x target/phase61/$binary && -f target/phase61/sender.so ]] || { echo 'Build the preview first (docs/phase61.md).'; exit 1; }
    work=$(mktemp -d /dev/shm/laterstep.XXXXXXXX)
    trap 'rm -rf -- "$work"' EXIT
    export WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-wayland-0}
    if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY=$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY; fi
    export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache
    export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state XDG_CURRENT_DESKTOP=LaterStep
    export XDG_DESKTOP_PORTAL_DIR=$work/portals PIPEWIRE_RUNTIME_DIR=$work PIPEWIRE_REMOTE=pipewire-0
    if [[ $mode == rdp* && ${LATERSTEP_FIXTURE_X11:-} == 1 && ${DISPLAY:-} =~ ^:[0-9]+$ ]]; then
        unset WAYLAND_DISPLAY
    else
        unset DISPLAY
    fi
    unset WAYLAND_SOCKET LATERSTEP_SESSION LATERSTEP_TRAY IBUS_ADDRESS IBUS_ADDRESS_FILE LATERSTEP_SMOKE LATERSTEP_PORTAL_TEST
    export GSETTINGS_BACKEND=memory GIO_USE_VFS=local
    mkdir -p "$work/portals" "$work/config/laterstep"
    if [[ ${LATERSTEP_REMOTE_IME_TEST:-0} == 1 ]]; then
        mkdir -p "$XDG_CONFIG_HOME/mozc"
        printf '[Input]\nMethod=mozc\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    fi
    sed 's/Interfaces=/Interfaces=org.freedesktop.impl.portal.RemoteDesktop;/' portal/laterstep.portal >"$work/portals/laterstep.portal"
    cp portal/laterstep-portals.conf "$work/portals/portals.conf"
    echo 'org.freedesktop.impl.portal.RemoteDesktop=laterstep' >>"$work/portals/portals.conf"
    export LATERSTEP_REMOTE_PREVIEW=1 XKB_DEFAULT_LAYOUT=jp
    timeout -k 4 "$duration" dbus-run-session -- bash scripts/remote-preview.sh "$mode" private
    exit
fi
[[ $HOME == "$XDG_RUNTIME_DIR" && $XDG_DESKTOP_PORTAL_DIR == "$HOME/portals" && $LATERSTEP_REMOTE_PREVIEW == 1 ]]
pids=()
cleanup(){
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    for _ in {1..20}; do
        kill -0 "${server:-}" 2>/dev/null || break
        sleep .05
    done
    if [[ -n ${server:-} ]]; then kill -KILL "$server" 2>/dev/null || true; fi
    wait || true
    grep -E '^(share |portal=|output=|lock=|Error:|thread )' "$HOME/server.log" || true
    if [[ $mode == rdp && -n ${LATERSTEP_RESULT_FILE:-} ]]; then
        grep -Ex 'share stopped: (local pointer|local keyboard|portal closed|requested|lock|input disconnected|revoked)' "$HOME/server.log" >>"$LATERSTEP_RESULT_FILE" || true
    fi
    if [[ $mode == rdp* ]]; then grep -E "assertion|ERROR" "$HOME/portal.log" || true; fi
}
trap cleanup EXIT
pipewire >"$HOME/pw.log" 2>&1 &
pids+=($!)
if [[ $binary == auto ]]; then export LATERSTEP_SMOKE=1 LATERSTEP_PORTAL_TEST=1; fi
unset nonce
nonce=
if [[ $mode == rdp* ]]; then
    read -r nonce </proc/sys/kernel/random/uuid
    nonce=${nonce//-/}
    [[ $nonce =~ ^[a-f0-9]{32}$ ]]
fi
target/phase61/"$binary" --portal "Nested-${LATERSTEP_OUTPUTS:-1}" <<<"$nonce" >"$HOME/server.log" 2>&1 &
server=$!
pids+=($server)
for _ in {1..150}; do grep -q '^WAYLAND_DISPLAY=' "$HOME/server.log" && break; sleep .05; done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$HOME/server.log")
[[ $socket == laterstep-* ]]
unset DISPLAY
export WAYLAND_DISPLAY=$socket GTK_A11Y=none GDK_BACKEND=wayland GTK_IM_MODULE=simple
if [[ ${LATERSTEP_REMOTE_IME_TEST:-0} == 1 ]]; then export GTK_IM_MODULE=wayland; fi
/usr/libexec/xdg-desktop-portal >"$HOME/portal.log" 2>&1 &
pids+=($!)
gdbus wait --session --timeout 10 org.freedesktop.portal.Desktop
if [[ $mode == rdp* ]]; then
    export PYTHONPATH=$PWD/tests/remote LATERSTEP_RDP_PID=$server
    if [[ $mode != rdp-test ]]; then
        echo "Open Desktop Settings > Remote Access in the test window."
        while kill -0 "$server" && [[ ! -f $HOME/rdp-start && ! -f $HOME/rdp-stop ]]; do sleep .2; done
        kill -0 "$server"
        [[ ! -f $HOME/rdp-stop ]] || exit 0
        if [[ $(<"$HOME/rdp-start") != unattended ]]; then nonce=; fi
    elif [[ ${LATERSTEP_TEST_ONCE:-0} != 1 ]]; then
        nonce=
    fi
    if [[ $mode == rdp-pair ]]; then export LATERSTEP_RDP_PAIR=1; else unset LATERSTEP_RDP_PAIR; fi
    shown=0
    WLOG_LEVEL=OFF timeout -k 2 600 /usr/bin/python3 -u preview/server.py <<<"$nonce" &
    unset nonce
    helper=$!
    pids+=($helper)
    while kill -0 "$helper" 2>/dev/null; do
        if [[ $shown == 0 && -f $HOME/rdp-state && $(<"$HOME/rdp-state") == permission ]]; then
            /usr/bin/python3 -u tests/remote/fixture.py &
            pids+=($!)
            shown=1
        fi
        if ! kill -0 "$server" || [[ -f $HOME/rdp-stop ]]; then
            kill "$helper" || true
            break
        fi
        sleep .2
    done
    if [[ -f $HOME/rdp-stop ]]; then
        wait "$helper" || true
        echo "rdp=stopped"
    else
        rc=0
        wait "$helper" || rc=$?
        if [[ $mode == rdp && -n ${LATERSTEP_RESULT_FILE:-} ]]; then
            case $rc in
                142) echo 'phase=handshake-timeout' >>"$LATERSTEP_RESULT_FILE" ;;
                124|137) echo 'phase=helper-timeout' >>"$LATERSTEP_RESULT_FILE" ;;
                *) echo "helper-exit=$rc" >>"$LATERSTEP_RESULT_FILE" ;;
            esac
        fi
        exit "$rc"
    fi
    exit
fi
/usr/bin/python3 -u tests/remote/desktop.py "$mode" "$server"
if [[ $mode == auto && ${LATERSTEP_REMOTE_IME_TEST:-0} != 1 ]]; then
    for _ in {1..100}; do
        grep -q '^lock=presented' "$HOME/server.log" && break
        sleep .05
    done
    awk '/^share stopped: lock$/ { stopped=1 }
         /^lock=presented$/ { presented=1; if (!stopped) bad=1 }
         END { exit bad || !presented }' "$HOME/server.log"
    echo 'PASS stopped before lock'
fi
