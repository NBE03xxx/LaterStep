#!/bin/bash
set -eu
log=$(mktemp)
LATERSTEP_STATS=1 target/debug/laterstep >"$log" &
server=$!
trap 'kill "$server" 2>/dev/null || true; cat "$log"; rm -f -- "$log"' EXIT
sleep 2
grep '^Pss:' "/proc/$server/smaps_rollup"
LC_ALL=C pidstat -u -p "$server" 1 5
