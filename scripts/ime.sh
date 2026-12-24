#!/bin/bash
set -euo pipefail
IBUS_ADDRESS=$(ibus address)
export IBUS_ADDRESS
work=$(mktemp -d)
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work"
mkdir -p "$work/laterstep"
printf '[Input]\nMethod=ibus\n' >"$work/laterstep/appearance.ini"
bin=target/debug/laterstep
"$bin" >"$work/log" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; rm -rf -- "$work"' EXIT
for i in {1..100}; do
    grep -q '^WAYLAND_DISPLAY=' "$work/log" && break
    sleep .05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
[[ $socket == laterstep-* ]]
export WAYLAND_DISPLAY="$socket"
timeout 180 "$bin" --run zenity --entry --width=480 --title='LaterStep 日本語入力テスト' \
    --text='「にほんご」を「日本語」に変換して確定し、OK を押してください。' |
    grep -Fxq '日本語'
echo 'PASS GTK Japanese input'
