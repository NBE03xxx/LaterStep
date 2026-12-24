#!/bin/bash
# Only the smoke-test build implements LATERSTEP_POWER_TEST. It never runs systemctl.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'cat "$work"/*.log; rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export LATERSTEP_SMOKE=1 LATERSTEP_OUTPUTS=2 LATERSTEP_SCALES=Nested-1=1.25,Nested-2=1.5
unset WAYLAND_DEBUG
LATERSTEP_POWER_TEST=logout timeout 8s target/laterstep-smoke >"$work/logout.log" 2>&1
grep -q '^PASS cancel' "$work/logout.log"
! grep -q '^power-test=' "$work/logout.log" || exit 1
LATERSTEP_POWER_TEST=missing LATERSTEP_LOCK_TEST="$work/missing" timeout 8s target/laterstep-smoke >"$work/missing.log" 2>&1
grep -q '^PASS failed lock' "$work/missing.log"
! grep -q '^power-test=suspend' "$work/missing.log" || exit 1
log="$work/lock.log"
LATERSTEP_POWER_TEST=suspend timeout 14s target/laterstep-smoke >"$log" 2>&1 &
pid=$!
for _ in {1..200}; do
    grep -q '^power-test=suspend' "$log" && break
    kill -0 "$pid" || break
    sleep .05
done
kill "$pid" 2>/dev/null || true
wait "$pid" || true
awk '/^power-test=reboot$/ {r++}
     /^power-test=poweroff$/ {p++}
     /^lock=presented$/ {locked=1}
     /^lock=surface$/ {n++}
     /^power-test=suspend$/ {if (!locked || n!=2) exit 1; s++}
     END {if (p!=1 || r!=1 || s!=1) exit 1}' "$log"
echo 'PASS logout, simulated reboot, poweroff and suspend after two lock surfaces'
