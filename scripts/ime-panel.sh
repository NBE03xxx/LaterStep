#!/bin/bash
# Run with the smoke-test build, a private IBus and disposable settings.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
mkdir -p "$XDG_CONFIG_HOME/laterstep" "$XDG_CONFIG_HOME/mozc"
printf '[Input]\nMethod=mozc\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
export LATERSTEP_SMOKE=1 LATERSTEP_IME_TEST=1
timeout 18s target/laterstep-smoke
