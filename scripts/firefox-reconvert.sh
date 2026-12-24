#!/bin/bash
# Temporary Snap profile and nested compositor. Only copy the test page's sample.
set -eu
cd "$(dirname "$0")/.."
export XKB_DEFAULT_LAYOUT=jp LATERSTEP_RECONVERT_TEST=1
log=target/firefox-select-copy.log
if LATERSTEP_TEST_COPY=1 bash scripts/ime-clients.sh firefox wayland >"$log" 2>&1; then
    echo "PASS Firefox ($log)"
else
    echo "FAIL Firefox ($log)"
    exit 1
fi
