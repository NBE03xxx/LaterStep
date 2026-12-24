#!/bin/bash
# Run against the smoke-test build in a disposable session.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work" XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" XAUTHORITY="$work/auth"
export XDG_CURRENT_DESKTOP=LaterStep GSETTINGS_BACKEND=dconf
unset DCONF_PROFILE WAYLAND_DISPLAY WAYLAND_SOCKET LATERSTEP_SESSION GTK_THEME GTK_USE_PORTAL DBUS_SESSION_BUS_ADDRESS
mkdir -m700 "$work/run"
mkdir -p "$work/config/laterstep"
xvfb-run -a -s "-screen 0 1700x1100x24" dbus-run-session -- bash -eu -o pipefail <<'INNER'
export LATERSTEP_SMOKE=1
gsettings set org.gnome.desktop.wm.preferences button-layout ':minimize,maximize,close'
gsettings set org.gnome.software download-updates false
for id in org.gnome.Nautilus org.gnome.TextEditor org.gnome.Software; do
    modes=(csd hybrid)
    if [[ ${FRAME_REVERSE:-0} == 1 ]]; then modes=(hybrid csd); fi
    for mode in "${modes[@]}"; do
        printf '[Desktop]\nFrame%s=%s\n[Appearance]\nMode=dark\nTextScale=125\n' "$id" "$mode" >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
        unset LATERSTEP_EXPECT_FRAME
        if [[ $mode == hybrid ]]; then export LATERSTEP_EXPECT_FRAME=1; fi
        LATERSTEP_FRAME_TEST="$id" timeout -k 2 18 target/laterstep-smoke | tee "$HOME/check.log"
        grep -q 'PASS .*fullscreen, maximize and restore' "$HOME/check.log"
        if [[ $mode == hybrid ]]; then grep -q 'PASS snap preview' "$HOME/check.log"; fi
        [[ $(gsettings get org.gnome.desktop.wm.preferences button-layout) == "':minimize,maximize,close'" ]]
        sleep 1
    done
done
INNER
