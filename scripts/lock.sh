#!/bin/bash
# Exercise the real lock client without submitting credentials.
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-check}
umask 077
unset WAYLAND_DEBUG
mkdir -p target/physical
log=$(mktemp target/physical/lock-test.XXXXXXXX.log)
echo "Log: $log"
work=$(mktemp -d)
# shellcheck disable=SC2329
cleanup() {
    local status=$?
    if [[ -n ${server:-} ]]; then
        kill "$server" 2>/dev/null || true
        wait "$server" 2>/dev/null || true
    fi
    rm -rf -- "$work"
    echo "exit=$status" >>"$log"
    if (( status != 0 )); then echo "FAIL - see $log" >&2; fi
}
trap cleanup EXIT
fail() { echo "$1" | tee -a "$log" >&2; exit 1; }
[[ $mode == check || $mode == visual || $mode == resume || $mode == rdp ]] || fail "Usage: bash scripts/lock.sh [check|visual|resume|rdp]"
echo "mode=$mode" >>"$log"
if [[ -z ${WAYLAND_DISPLAY:-} && -z ${DISPLAY:-} && -z ${WAYLAND_SOCKET:-} ]]; then
    fail "E01 No display. Run this in a terminal window on the GNOME desktop."
fi
[[ -x target/laterstep-smoke ]] || fail "E02 Missing target/laterstep-smoke. See docs/integration.md."
export XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_DATA_HOME=$work/data
export LATERSTEP_SMOKE=1 LATERSTEP_OUTPUTS=2 LATERSTEP_SCALES=Nested-1=1.25,Nested-2=1.5
export LATERSTEP_LOCK_TEST=${LATERSTEP_LOCK_TEST:-builtin}
[[ $LATERSTEP_LOCK_TEST == builtin || -x $LATERSTEP_LOCK_TEST ]] || export LATERSTEP_LOCK_TEST=$PWD/target/locker/usr/bin/swaylock
[[ $LATERSTEP_LOCK_TEST == builtin || -x $LATERSTEP_LOCK_TEST ]] || fail "E03 Missing swaylock. Install with: sudo apt install swaylock"
unset LATERSTEP_WAKE_TEST LATERSTEP_WAKE_FAIL_TEST LATERSTEP_SLEEP_RDP_TEST
if [[ $mode == rdp ]]; then
    for stage in waiting auth permission view control; do
        LATERSTEP_SLEEP_RDP_TEST=$stage timeout 10s target/laterstep-smoke >>"$log" 2>&1
        grep -x "PASS sleep revoked $stage" "$log"
    done
    exit 0
fi
if [[ $mode == resume ]]; then
    LATERSTEP_WAKE_TEST=1 timeout 20s target/laterstep-smoke >>"$log" 2>&1
    grep -q '^resume=focus-restored' "$log"
    [[ $(grep -c '^resume=restart' "$log") == 1 ]]
    [[ $(grep -c '^resume=ready' "$log") == 3 ]]
    grep -q '^resume=unavailable' "$log"
    grep -q '^lock=early-unlock-rejected' "$log"
    if grep -q '^lock=unlocked' "$log"; then exit 1; fi
    grep '^PASS resume' "$log"
    LATERSTEP_WAKE_FAIL_TEST=1 LATERSTEP_LOCK_TEST="$work/missing" timeout 20s target/laterstep-smoke >>"$log" 2>&1
    [[ $(grep -c '^lock failed:' "$log") == 2 ]]
    grep '^PASS queued sleep' "$log"
    grep '^PASS shield' "$log"
    exit 0
fi
target/laterstep-smoke >>"$log" 2>&1 &
server=$!
for _ in {1..160}; do
    grep -q '^WAYLAND_DISPLAY=' "$log" && break
    kill -0 "$server" 2>/dev/null || break
    sleep .05
done
grep -q '^WAYLAND_DISPLAY=' "$log" || fail "E04 LaterStep failed to start."
if [[ $mode == visual ]]; then
    echo "Place the two windows side by side. Lock in 15s, then exit after 20s. DO NOT type a password."
    sleep 15
fi
kill -USR2 "$server"
wait_for_locker() {
    local count=$1
    for _ in {1..120}; do
        if [[ $(grep -c '^lock=presented' "$log") -ge $count &&
              $(grep -Ec '^(lock|resume)=surface$' "$log") -ge $((count * 2)) ]]; then
            return 0
        fi
        sleep .05
    done
    fail "E05 Lock was not confirmed on both outputs."
}
wait_for_locker 1
grep -q 'lock=presented' "$log" || fail "E05 Lock was not confirmed."
[[ $(grep -Ec '^(lock|resume)=surface$' "$log") -ge 2 ]] || fail "E06 Two lock surfaces were not confirmed."
if [[ $mode == visual ]]; then
    sleep 20
    kill -0 "$server"
    if grep -q '^lock=unlocked' "$log"; then exit 1; fi
    echo 'PASS two lock surfaces' | tee -a "$log"
    exit 0
fi
kill -KILL "$(pgrep -P "$server" -x "laterstep-lock|swaylock")"
wait_for_locker 2
[[ $(grep -c '^lock=presented' "$log") -ge 2 ]]
[[ $(grep -c '^lock=retry' "$log") == 1 ]]
[[ $(grep -Ec '^(lock|resume)=surface$' "$log") -ge 4 ]]
kill -KILL "$(pgrep -P "$server" -x "laterstep-lock|swaylock")"
for _ in {1..100}; do
    grep -q '^resume=unavailable$' "$log" && break
    sleep .05
done
grep -q '^resume=unavailable$' "$log"
[[ $(grep -c '^lock=shielded' "$log") == 2 ]]
kill -USR2 "$server"
wait_for_locker 3
[[ $(grep -c '^lock=presented' "$log") == 3 && $(grep -Ec '^(lock|resume)=surface$' "$log") == 6 ]]
if grep -q '^lock=unlocked' "$log"; then exit 1; fi
echo 'PASS lock protocol, automatic recovery and manual retry' | tee -a "$log"
