#!/bin/bash
# Compare two native GPU seats with disposable profiles; run from a text VT.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(tty) =~ ^/dev/tty[0-9]+$ && -z ${DISPLAY-}${WAYLAND_DISPLAY-} && $EUID != 0 ]] ||
    { echo 'Run on a text VT (Ctrl+Alt+F3) as a regular user.'; exit 1; }
[[ -x target/release/laterstep && -f target/laterstep-test-av.webm && -n ${XDG_RUNTIME_DIR:-} ]]
umask 077
work=$(mktemp -d)
server=
cleanup() {
    if [[ -n $server ]]; then
        kill "$server" 2>/dev/null || true
        wait "$server" 2>/dev/null || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
lib="$PWD/target/kms-deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
if [[ -f $lib/libseat.so.1 ]]; then export LD_LIBRARY_PATH="$lib"; fi
mkdir -p target/physical
export XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
export LIBSEAT_BACKEND=logind LATERSTEP_RENDERER=gpu LATERSTEP_FIREFOX_TEST=1
unset WAYLAND_SOCKET LATERSTEP_SESSION
for mode in shm dmabuf; do
    enabled=0
    [[ $mode == dmabuf ]] && enabled=1
    log="target/physical/firefox-decode-$mode.log"
    LATERSTEP_DMABUF=$enabled target/release/laterstep --drm >"$log" 2>&1 &
    server=$!
    socket=
    for _ in {1..150}; do
        socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$log")
        [[ -n $socket && -S $XDG_RUNTIME_DIR/$socket ]] && break
        kill -0 "$server" 2>/dev/null || break
        sleep .1
    done
    if [[ -z $socket || ! -S $XDG_RUNTIME_DIR/$socket ]]; then
        tail -12 "$log"
        exit 1
    fi
    # The compositor's private directories and libseat path are unrelated to Snap.
    env -u XDG_CONFIG_HOME -u XDG_CACHE_HOME -u XDG_DATA_HOME -u XDG_STATE_HOME -u LD_LIBRARY_PATH \
        -u DISPLAY WAYLAND_DISPLAY="$socket" python3 scripts/firefox-video.py --decode-test "$mode"
    kill "$server"
    wait "$server"
    server=
done
