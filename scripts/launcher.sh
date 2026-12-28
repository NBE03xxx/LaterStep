#!/bin/bash
# Run against an isolated desktop and a private Mozc context.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work" XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" XAUTHORITY="$work/auth"
export XDG_CURRENT_DESKTOP=LaterStep XKB_DEFAULT_LAYOUT=jp GSK_RENDERER=cairo
unset WAYLAND_DISPLAY WAYLAND_SOCKET LATERSTEP_SESSION IBUS_ADDRESS IBUS_ADDRESS_FILE
mkdir -m700 "$work/run"
mkdir -p "$work/config/laterstep" "$work/config/mozc" "$work/data/applications"
printf '[Input]\nMethod=mozc\n[Desktop]\nFirst=ls-test-a;ls-test-b;\n[Appearance]\nTextScale=120\n' >"$work/config/laterstep/appearance.ini"
if [[ ${1:-} == classic ]]; then
    printf 'MenuStyle=classic\n' >>"$work/config/laterstep/appearance.ini"
fi
for id in a b; do
    name=Terminal
    if [[ $id == a ]]; then name=日本語; fi
    printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=utilities-terminal\nCategories=Utility;\nExec=/usr/bin/touch %s/opened\n' "$name" "$work" >"$work/data/applications/ls-test-$id.desktop"
done
sed -i 's|^Exec=.*|Exec=/usr/bin/zenity --entry --text=LaterStep|' "$work/data/applications/ls-test-b.desktop"
printf '[Desktop Entry]\nType=Application\nNoDisplay=true\nName=Hidden\nExec=/usr/bin/true\n' >"$work/data/applications/ls-test-hidden.desktop"
if [[ -z ${LATERSTEP_LAUNCHER_BENCH:-} ]]; then
    for field in Hidden=true OnlyShowIn=OtherDesktop\; NotShowIn=LaterStep\; TryExec=/nonexistent/ls-missing; do
        printf '[Desktop Entry]\nType=Application\nName=Excluded\n%s\nExec=/usr/bin/true\n' "$field" >"$work/data/applications/ls-excluded-${field%%=*}.desktop"
    done
    printf 'OnlyShowIn=LaterStep;\nComment=LaterStepSearchProbe\n' >>"$work/data/applications/ls-test-a.desktop"
fi
if [[ ${1:-} == catalog ]]; then
    export LATERSTEP_TEST_ENTRY="$work/data/applications/ls-test-catalog.desktop"
else
    unset LATERSTEP_TEST_ENTRY
fi
export LATERSTEP_SMOKE=1 LATERSTEP_LAUNCHER_TEST=1
xvfb-run -a -s '-screen 0 1600x1000x24' dbus-run-session -- timeout 18s target/laterstep-smoke
