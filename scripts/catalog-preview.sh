#!/bin/bash
# Exercise the development build without modifying the host's desktop entries.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} || ! -x target/debug/laterstep ]]; then
    echo 'Run cargo build --locked first, then run this script in a desktop terminal.' >&2
    exit 1
fi
if [[ ${1:-} != isolated ]]; then
    exec dbus-run-session -- bash scripts/catalog-preview.sh isolated
fi
export XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}"
work=$(mktemp -d)
server=
cleanup() {
    if [[ -n $server ]]; then
        kill "$server" 2>/dev/null || true
        wait "$server" || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
unset LATERSTEP_SESSION LATERSTEP_TRAY IBUS_ADDRESS IBUS_ADDRESS_FILE
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" GSETTINGS_BACKEND=memory
dir="$XDG_DATA_HOME/applications"
mkdir -p "$dir"
entry="$dir/laterstep-preview.desktop"
register() {
    printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=%s\nCategories=Utility;\nExec=/usr/bin/true\n' "$1" "$2" >"$work/entry"
    mv "$work/entry" "$entry"
}
step() {
    read -r -p "$1 [Enter] " ignored
    kill -0 "$server" 2>/dev/null || { tail -10 "$work/log"; exit 1; }
}
target/debug/laterstep >"$work/log" 2>&1 &
server=$!
step '試験窓が開いたら、この端末で試験用アプリを追加します。'
register 'AAA LaterStep 1' utilities-terminal
step '試験窓で「アプリケーション」→「すべて」を開き、AAA LaterStep 1 を確認後、名前とアイコンを変更します。'
register 'AAA LaterStep 2' folder
step '一覧を開いたまま F5 で AAA LaterStep 2 を確認後、登録を削除します。'
rm "$entry"
step '一覧を閉じて開き直し、試験用アプリが消えたことを確認後、終了します。'
