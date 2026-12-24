#!/bin/bash
# All notifications stay on a private session bus.
set -euo pipefail
cd "$(dirname "$0")/.."
unset LATERSTEP_SESSION LATERSTEP_TRAY
export GIO_USE_VFS=local LATERSTEP_SMOKE=1 LATERSTEP_NOTICE_TEST=1 vblank_mode=0
timeout -k 2 20s dbus-run-session -- /usr/bin/python3 -I tests/notifications.py
