#!/bin/bash
# Start a private bus without a display, like a user manager before login.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
host=${WAYLAND_DISPLAY:-wayland-0}
[[ $host == /* ]] || host="$XDG_RUNTIME_DIR/$host"
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET LATERSTEP_SESSION IBUS_ADDRESS
export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache
export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state XDG_CURRENT_DESKTOP=GNOME
export GSETTINGS_BACKEND=memory GIO_USE_VFS=local
mkdir -p "$XDG_CONFIG_HOME/"{laterstep,mozc} "$XDG_DATA_HOME/xdg-desktop-portal"
cp packaging/laterstep-portals.conf "$XDG_DATA_HOME/xdg-desktop-portal/"
printf '[Input]\nMethod=mozc\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
# Give the real editor a disposable document to verify committed text.
touch "$work/input.txt"
cat >"$work/gnome-text-editor" <<'EOF'
#!/bin/sh
exec /usr/bin/gnome-text-editor "$@" "$HOME/input.txt"
EOF
chmod +x "$work/gnome-text-editor"
export PATH="$work:$PATH"
export LATERSTEP_SMOKE=1 LATERSTEP_LOGIN_TEST=1 LATERSTEP_TRAY=1
timeout -k 3 18 dbus-run-session -- env WAYLAND_DISPLAY="$host" XDG_CURRENT_DESKTOP=LaterStep target/laterstep-smoke
