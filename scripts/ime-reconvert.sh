#!/bin/bash
# Fixed sample only. Keep the helper protocol and candidate strings out of logs.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
export IBUS_ADDRESS_FILE="$work/address" IBUS_ADDRESS="unix:path=$work/bus"
export GIO_USE_VFS=local GDK_BACKEND=wayland
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
mkdir -p "$XDG_CONFIG_HOME/mozc"
{
    sleep 1
    echo 'begin 1'
    sleep .5
    echo 'mode 1'
    sleep .4
    # nihongo, Space, Enter
    for key in '110 49' '105 23' '104 35' '111 24' '110 49' '103 34' '111 24' '32 57' '65293 28'; do
        echo "key $key 0"
        sleep .15
    done
    # Selected 日本語, Henkan, Space, Enter
    if [[ ${1:-} == primary ]]; then
        echo 'around 3 3 5pel5pys6Kqe 1'
        sleep .5
        echo 'reconvert 5pel5pys6Kqe'
    else
        echo 'around 3 0 5pel5pys6Kqe 1'
        sleep .5
        echo 'key 65315 92 0'
    fi
    sleep .6
    echo 'key 32 57 0'
    sleep .5
    echo 'key 65293 28 0'
    sleep .25
    echo end
} | timeout 15 dbus-run-session -- /usr/bin/python3 -I src/ime.py | awk -v path_mode="${1:-normal}" '
    $1 == "text" && $3 == "commit" && $5 == "5pel5pys6Kqe" { first = 1 }
    first && $1 == "page" && $2 == 1 && $4 == "ニホンゴ" { selected = 1 }
    selected && $1 == "text" && $3 == "commit" && $5 == "44OL44Ob44Oz44K0" { done = 1 }
    path_mode == "primary" && $3 == "delete" { bad = 1 }
    END { done = done && !bad; print done ? "PASS Mozc reconversion" : "FAIL Mozc reconversion"; exit !done }
'
