#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
unset WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS
ulimit -c 0
export LATERSTEP_XVFB_TEST=rdp
timeout -k 5 160 xvfb-run -a -s "-noreset -screen 0 1280x800x24 -nolisten tcp" /usr/bin/python3 tests/remote/rdp.py </dev/null
