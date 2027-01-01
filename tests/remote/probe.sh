#!/bin/bash
# Run with libei-dev, libeis-dev, python3-gi and xdg-desktop-portal.
set -euo pipefail
cd "$(dirname "$0")"
ulimit -c 0
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cc -Wall -Wextra -Werror -shared -fPIC $(pkg-config --cflags libei-1.0 libeis-1.0) \
  input.c -o "$work/probe.so" -leis -l:libei.so.1
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work XDG_DATA_HOME=$work
export XDG_CURRENT_DESKTOP=LaterStepProbe XDG_DESKTOP_PORTAL_DIR=$work
printf '[preferred]\norg.freedesktop.impl.portal.RemoteDesktop=probe\n' >"$work/portals.conf"
cat >"$work/probe.portal" <<'PORTAL'
[portal]
DBusName=org.freedesktop.impl.portal.desktop.laterstep_probe
Interfaces=org.freedesktop.impl.portal.RemoteDesktop;
PORTAL
timeout -k 2 15 dbus-run-session -- /usr/bin/python3 portal.py "$work/probe.so"
