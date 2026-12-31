#!/bin/bash
# Smoke-test binary only. No commands are sent to real drives.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
unset LATERSTEP_SESSION LATERSTEP_TRAY LATERSTEP_MEDIA_PREVIEW
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
LATERSTEP_SMOKE=1 LATERSTEP_MEDIA_TEST=1 timeout -k 2 15 target/laterstep-smoke | tee "$work/log"
grep -q 'PASS media layout' "$work/log"
