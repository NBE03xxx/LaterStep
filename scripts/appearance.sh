#!/bin/bash
set -euo pipefail
mkdir -p target/probes
if pkg-config --exists Qt6Widgets; then
    flags=$(pkg-config --cflags --libs Qt6Widgets)
    read -r -a qt_flags <<<"$flags"
    g++ -std=c++17 -fPIC tests/qt_probe.cpp "${qt_flags[@]}" -o target/probes/check
else
    q=target/probes/usr/include/x86_64-linux-gnu/qt6
    g++ -std=c++17 -fPIC -I"$q" -I"$q/QtWidgets" -I"$q/QtCore" -I"$q/QtGui" tests/qt_probe.cpp \
        -l:libQt6Widgets.so.6 -l:libQt6Gui.so.6 -l:libQt6Core.so.6 -o target/probes/check
fi
work=$(mktemp -d)
export XDG_CONFIG_HOME=$work XDG_CACHE_HOME=$work
mkdir -p "$work/laterstep"
trap 'if [[ -n ${sender:-} ]]; then kill "$sender" 2>/dev/null || true; fi; kill "$pid" 2>/dev/null || true; wait "$pid" || true; rm -rf -- "$work"' EXIT
bin=target/debug/laterstep
args=()
if [[ ${1:-} == x11 ]]; then
    args=(--xwayland)
    unset DISPLAY XAUTHORITY
fi
retained=0
if [[ ${3:-} == keep ]]; then
    LATERSTEP_SMOKE=1 LATERSTEP_TRANSFER_TEST=keep target/laterstep-smoke "${args[@]}" >"$work/log" &
else
    "$bin" "${args[@]}" >"$work/log" &
fi
pid=$!
for _ in {1..100}; do
    grep -q '^WAYLAND_DISPLAY=' "$work/log" && break
    sleep 0.05
done
socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
test -n "$socket"
[[ $socket == laterstep-* ]]
export WAYLAND_DISPLAY="$socket"
# Query the disposable PrivateProfile, independent of the login session.
# GTK 3 honors GTK_USE_PORTAL even when GTK 4 uses GDK_DEBUG=no-portals.
unset GTK_USE_PORTAL
export GDK_DEBUG=no-portals
unset PROBE_TOKEN PROBE_TEXT PROBE_X11 PROBE_FILE PROBE_MIME PROBE_SAVE
expect_setting() {
    if ! grep -Fq "$1" "$work/settings"; then
        echo "FAIL $cmd $mode: expected $1" >&2
        grep -F "${1%%:*}:" "$work/settings" >&2 || true
        exit 1
    fi
}
for mode in light dark; do
    cat > "$work/laterstep/appearance.ini" <<INI
[Appearance]
PrivateProfile=true
Mode=$mode
Font=DejaVu Sans
FontSize=13
CursorSize=31
INI
    echo "$mode"
    for cmd in gtk-query-settings gtk4-query-settings; do
        "$bin" --run "$cmd" > "$work/settings"
        expect_setting 'gtk-font-name: "DejaVu Sans 13"'
        expect_setting 'gtk-icon-theme-name: "Yaru"'
        expect_setting 'gtk-cursor-theme-name: "Yaru"'
        expect_setting 'gtk-cursor-theme-size: 31'
        theme=Yaru-prussiangreen
        if [[ $mode == dark ]]; then theme+=-dark; fi
        expect_setting "gtk-theme-name: \"$theme\""
        echo "PASS $cmd $mode"
    done
    PROBE=$mode timeout 5 "$bin" --run target/probes/check
done
# Accessed via nameref in transfer.
# shellcheck disable=SC2034
gtk=(/usr/bin/python3 tests/gtk_probe.py)
# Accessed via nameref in transfer.
# shellcheck disable=SC2034
qt=(target/probes/check)
transfer() {
    local -n src=$1 dst=$2
    export PROBE_TOKEN
    PROBE_TOKEN=$(tr -d '-' </proc/sys/kernel/random/uuid)
    : >"$work/ready"
    PROBE=send timeout 10 "$bin" --run "${src[@]}" >"$work/ready" &
    sender=$!
    for _ in {1..100}; do
        grep -q "^ready$" "$work/ready" && break
        sleep .05
    done
    grep -q "^ready$" "$work/ready"
    if [[ ${keep:-} == yes ]]; then
        retained=$((retained+1))
        for _ in {1..100}; do
            [[ $(grep -c '^PASS clipboard retained' "$work/log") == "$retained" ]] && break
            sleep .05
        done
        [[ $(grep -c '^PASS clipboard retained' "$work/log") == "$retained" ]]
        kill "$sender"
        wait "$sender" || true
        unset sender
    fi
    local saved=
    if [[ -n ${PROBE_FILE:-} ]]; then
        saved="$work/受信 #$PROBE_TOKEN.${PROBE_FILE##*/}"
    fi
    PROBE_SAVE="$saved" PROBE=receive timeout 8 "$bin" --run "${dst[@]}"
    if [[ -n $saved ]]; then
        cmp "$PROBE_FILE" "$saved"
        echo "PASS saved $2 ${PROBE_FILE##*/}"
    fi
    if [[ -n ${sender:-} ]]; then
        kill "$sender"
        wait "$sender" || true
        unset sender
    fi
    echo "PASS $1 -> $2 ${PROBE_MIME:-default}"
}
if [[ ${1:-} == x11 ]]; then
    for _ in {1..100}; do
        grep -q '^DISPLAY=' "$work/log" && break
        sleep .05
    done
    display=$(sed -n 's/^DISPLAY=//p' "$work/log")
    [[ $display =~ ^:[0-9]+$ ]]
    # Accessed via nameref in transfer.
    # shellcheck disable=SC2034
    xcb=(env DISPLAY="$display" PROBE_X11="$display" QT_QPA_PLATFORM=xcb target/probes/check)
    export PROBE_TEXT=1
    if [[ ${3:-} == keep ]]; then keep=yes; fi
    transfer gtk xcb
    transfer xcb gtk
else
    transfer gtk qt
    transfer qt gtk
fi
if [[ ${2:-} == data ]]; then
    if [[ ${3:-} == keep ]]; then keep=yes; fi
    other=qt
    if [[ ${1:-} == x11 ]]; then other=xcb; fi
    python3 - "$work" <<'PY'
import os, sys, struct, zlib, pathlib
root = pathlib.Path(sys.argv[1])
def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
pixels = b"".join(b"\0" + os.urandom(3072) for _ in range(768))
(root / "image").write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1024,768,8,2,0,0,0))
    + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))
(root / "text").write_bytes(("日本語と English\n"*120000).encode())
PY
    for kind in image text; do
        export PROBE_FILE="$work/$kind"
        export PROBE_MIME=image/png
        if [[ $kind == text ]]; then export PROBE_MIME='text/plain;charset=utf-8'; fi
        transfer gtk "$other"
        transfer "$other" gtk
    done
fi
