#!/bin/bash
set -euo pipefail
work=$(mktemp -d)
trap 'for pid in ${pids:-}; do kill "$pid" 2>/dev/null || true; done; cat "$work/log"; rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work"
unset DISPLAY XAUTHORITY
args=(--xwayland)
label=DISPLAY
if [[ ${1:-} == lazy ]]; then
    args=()
    label=X11_LISTEN
    if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
    export XDG_RUNTIME_DIR="$work" XDG_DATA_HOME="$work/data" LATERSTEP_X11_LAZY_TEST=1
    mkdir -p "$XDG_DATA_HOME/applications"
    cat > "$XDG_DATA_HOME/applications/laterstep-unknown.desktop.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Test X11
Comment=Window list test
StartupWMClass=Xmessage
Exec=xmessage -title First -geometry 240x120+120+120 "X11 first"
Actions=new-private-window;new-window;
[Desktop Action new-private-window]
Name=Private
Exec=xmessage -title Private "Wrong action"
[Desktop Action new-window]
Name=New Window
Exec=xmessage -title NewWindow -geometry 240x120+120+120 "New window"
EOF
fi
if [[ -n ${LATERSTEP_RULE_TEST:-} ]]; then
    mkdir -p "$work/laterstep"
    printf "Xmessage\tMissing-1\t174\t82\t760\t660\n" >"$work/laterstep/windows.conf"
fi
LATERSTEP_SMOKE=1 LATERSTEP_X11_TEST=1 timeout 15s target/laterstep-smoke "${args[@]}" >"$work/log" &
server=$!
pids=$server
for i in {1..100}; do
    grep -q "^${label}=" "$work/log" && break
    sleep .05
done
display=$(sed -n "s/^${label}=//p" "$work/log")
[[ $display =~ ^:[0-9]+$ ]]
export DISPLAY=$display
if [[ $label == X11_LISTEN ]]; then
    for i in {1..100}; do
        grep -q '^DISPLAY=' "$work/log" && break
        sleep .05
    done
    grep -Fxq "DISPLAY=$display" "$work/log"
    auth=("$work"/laterstep-x11-*/Xauthority)
    [[ ${#auth[@]} == 1 && -s ${auth[0]} ]]
    export XAUTHORITY=${auth[0]}
    echo "PASS deferred X11 startup"
else
    xmessage -title First -geometry 240x120+120+120 "X11 first" &
    pids="$! $pids"
fi
sleep .5
xmessage -title Second -geometry 260x140+420+210 "X11 second" &
pids="$! $pids"
wait "$server"
if [[ -n ${LATERSTEP_RULE_TEST:-} ]]; then
    grep -q "^PASS window rules" "$work/log"
    exit
fi
if [[ ${LATERSTEP_WINDOW_TEST:-0} == 1 ]]; then
    grep -q "^PASS window operations" "$work/log"
elif [[ ${LATERSTEP_SNAP_TEST:-0} == 1 ]]; then
    grep -q "^PASS snap preview" "$work/log"
elif [[ ${LATERSTEP_GROUP_TEST:-0} == 1 ]]; then
    grep -q '^PASS persistent groups' "$work/log"
elif [[ ${LATERSTEP_SWITCH_LOAD:-0} == 1 ]]; then
    grep -q "^PASS 1000 workspace switches" "$work/log"
elif [[ ${LATERSTEP_PLACEMENT_TEST:-0} == 1 ]]; then
    grep -q '^PASS placement' "$work/log"
else
    grep -q '^PASS rootless' "$work/log"
fi
if [[ $label == X11_LISTEN ]]; then
    [[ $(grep -c '^DISPLAY=' "$work/log") == 1 ]]
    grep -Fxq "DISPLAY=$display" "$work/log"
    [[ ! -e $XAUTHORITY ]]
    echo "PASS shared XWayland and authority cleanup"
fi
