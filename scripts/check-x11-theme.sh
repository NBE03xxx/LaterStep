#!/bin/bash
# Exercise an unthemed GTK file chooser on a private, lazily started XWayland.
set -euo pipefail
cd "$(dirname "$0")/.."
unset GTK_THEME GTK_USE_PORTAL GDK_BACKEND GDK_DEBUG WAYLAND_DISPLAY WAYLAND_SOCKET
unset DBUS_SESSION_BUS_ADDRESS XDG_DATA_DIRS XDG_CONFIG_DIRS LATERSTEP_SESSION DISPLAY XAUTHORITY
export GSETTINGS_BACKEND=memory GIO_USE_VFS=local GTK_A11Y=none NO_AT_BRIDGE=1
for mode in dark light; do
    (
        work=$(mktemp -d)
        trap 'rm -rf -- "$work"' EXIT
        export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config
        export XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
        mkdir -p "$work/config/laterstep"
        printf '[Appearance]\nMode=%s\nTheme=Adwaita\nFont=DejaVu Sans\nFontSize=12\nTextScale=125\n' "$mode" > "$work/config/laterstep/appearance.ini"
        timeout -k 2 20 xvfb-run -a -s "-screen 0 1280x800x24 -nolisten tcp" dbus-run-session -- bash -eu -c '
            "$1" >"$HOME/log" 2>&1 &
            server=$!
            trap "kill $server 2>/dev/null || :; wait $server || :" EXIT
            for i in {1..100}; do grep -q "^X11_LISTEN=" "$HOME/log" && break; sleep .05; done
            auth=("$HOME"/laterstep-x11-*/Xauthority)
            DISPLAY=$(sed -n "s/^X11_LISTEN=//p" "$HOME/log")
            export DISPLAY XAUTHORITY="${auth[0]}" GDK_BACKEND=x11
            [[ $DISPLAY =~ ^:[0-9]+$ && -s $XAUTHORITY ]] || { tail -5 "$HOME/log"; exit 1; }
            /usr/bin/python3 tests/x11_theme.py "$2"
            GTK_THEME=Adwaita:dark /usr/bin/python3 tests/x11_theme.py dark
        ' -- "${1:-target/debug/laterstep}" "$mode"
    )
done
