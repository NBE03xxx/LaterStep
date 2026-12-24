#!/bin/bash
# Read host values only. No Bluetooth, brightness or audio changes.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
export LATERSTEP_SMOKE=1 LATERSTEP_DEVICE_TEST=read
timeout 16s target/laterstep-smoke
if [[ ${1:-} == manager ]]; then
    export LATERSTEP_DEVICE_TEST=manager
    timeout 16s target/laterstep-smoke
fi
if [[ ${1:-} == status ]]; then
    mkdir -p "$XDG_CONFIG_HOME/laterstep"
    printf '[Status]\nVolume=false\nBattery=true\nBluetooth=true\nIME=false\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    LATERSTEP_DEVICE_TEST=status timeout -k 2 16s target/laterstep-smoke
fi
