#!/bin/bash
# Start twice with the same disposable configuration to check persistence.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
    echo 'Run this script in a desktop terminal.' >&2
    exit 1
fi
if [[ ${1:-} != isolated ]]; then
    cargo build --locked --quiet
    exec dbus-run-session -- bash scripts/pin-preview.sh isolated
fi
work=$(mktemp -d)
server=
stop_preview() {
    if [[ -n $server ]]; then
        kill "$server" 2>/dev/null || true
        wait "$server" || true
        server=
    fi
}
trap 'stop_preview; rm -rf -- "$work"' EXIT
unset LATERSTEP_SESSION LATERSTEP_TRAY IBUS_ADDRESS IBUS_ADDRESS_FILE
export XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}"
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" GSETTINGS_BACKEND=memory
mkdir -p "$XDG_CONFIG_HOME/laterstep"
cat >"$XDG_CONFIG_HOME/laterstep/pins" <<'PINS'
4 org.gnome.Nautilus
4 org.gnome.TextEditor
4 org.gnome.Calculator
4 org.gnome.Calendar
0 org.gnome.Ptyxis
0 org.gnome.clocks
0 org.gnome.Calculator
PINS
for pass in 1 2; do
    : >"$work/log"
    target/debug/laterstep >"$work/log" 2>&1 &
    # The process writes the socket name when it is ready.
    server=$!
    for ((i=0;i<100;i++)); do
        if grep -q '^WAYLAND_DISPLAY=' "$work/log"; then break; fi
        if ! kill -0 "$server" 2>/dev/null; then tail -10 "$work/log"; exit 1; fi
        sleep .05
    done
    if [[ $pass == 1 ]]; then
        echo '試験窓でピンを交換してください。端末で Enter を押すと同じ配置で再起動します。'
    else
        echo '配置を確認し、端末で Enter を押すと試験を終了します。'
    fi
    read -r ignored
    stop_preview
done
