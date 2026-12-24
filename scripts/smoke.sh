#!/bin/bash
set -eu
# Keep the nested fixture independent of an enclosing GDM LaterStep session.
unset LATERSTEP_SESSION LATERSTEP_TRAY
work=$(mktemp -d)
cleanup() {
    for pid in ${pids:-}; do kill "$pid" 2>/dev/null || true; done
    cat "$work/log"
    rm -rf -- "$work"
}
trap cleanup EXIT
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work"
if [[ ${LATERSTEP_TEST_EFFECTS:-0} == 1 ]]; then
    mkdir -p "$work/laterstep"
    printf '[Effects]\nMenuBlur=true\nMenuTransparency=true\n' >"$work/laterstep/appearance.ini"
fi
if [[ -n ${LATERSTEP_TEST_STATUS:-} ]]; then
    mkdir -p "$work/laterstep"
    printf '[Status]\n%s=false\n' "$LATERSTEP_TEST_STATUS" >>"$work/laterstep/appearance.ini"
fi
export XDG_DATA_HOME="$work/data"
mkdir -p "$XDG_DATA_HOME/applications"
cat > "$XDG_DATA_HOME/applications/qt6ct.desktop" <<'EOF'
[Desktop Entry]
Type=Application
DBusActivatable=true
StartupWMClass=LaterStepTestAlias
Name=000 LaterStep test
Categories=Settings;Utility;
Exec=zenity --info --text=LaterStep-pin-test
Icon=preferences-system
EOF
cat > "$XDG_DATA_HOME/applications/laterstep-hidden.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=000 Hidden test
Exec=zenity
NoDisplay=true
EOF
if [[ ${1:-} == qt ]]; then
    # Provide the unpacked Qt executable and its private library to this launcher only.
    export PATH="$PWD/target/qt/usr/bin:$PATH"
    sed -i 's|^Exec=.*|Exec=env LD_LIBRARY_PATH=target/qt/usr/lib/x86_64-linux-gnu qt6ct|' "$XDG_DATA_HOME/applications/qt6ct.desktop"
    export LATERSTEP_EXPECT_QT=1
fi
if [[ -n ${LATERSTEP_RULE_TEST:-} ]]; then
    mkdir -p "$work/laterstep"
    printf "qt6ct\tMissing-1\t174\t82\t760\t660\n" >"$work/laterstep/windows.conf"
fi
LATERSTEP_SMOKE=1 timeout 12s target/laterstep-smoke >"$work/log" &
server=$!
pids=$server
for _ in {1..100}; do
    grep -q '^WAYLAND_DISPLAY=' "$work/log" && break
    sleep 0.05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
test -n "$socket"
export WAYLAND_DISPLAY="$socket"
QT_QPA_PLATFORM=wayland LD_LIBRARY_PATH="$PWD/target/qt/usr/lib/x86_64-linux-gnu" target/qt/usr/bin/qt6ct &
pids="$pids $!"
sleep 1
GSK_RENDERER=cairo GDK_BACKEND=wayland zenity --entry --text=LaterStep &
pids="$pids $!"
wait "$server"
if [[ -n ${LATERSTEP_RULE_TEST:-} ]]; then
    grep -q "^PASS window rules" "$work/log"
    exit
fi
if [[ -n ${LATERSTEP_WINDOW_TEST:-} ]]; then
    grep -q "^PASS window operations" "$work/log"
    exit
fi
grep -q "^PASS application menu" "$work/log"
