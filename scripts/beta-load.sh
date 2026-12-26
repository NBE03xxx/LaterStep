#!/bin/bash
# Run on a dedicated test guest. No changes to the login session or power policy.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
seconds=${1:-28800}
video=${2:-7200}
[[ $seconds =~ ^[1-9][0-9]{0,5}$ && $video =~ ^[1-9][0-9]{0,5}$ ]] || exit 2
(( seconds >= 60 && video <= seconds )) || exit 2
size=20
binary=target/release/laterstep
case ${3:-repeat} in
    repeat) ;;
    mixed)
        size=100
        binary=target/laterstep-soak
        export LATERSTEP_SMOKE=1 LATERSTEP_SOAK=1 LATERSTEP_RESTART_CLIENT=1
        ;;
    *) exit 2 ;;
esac
test -x "$binary"
test -r target/laterstep-test-av.webm
report=$(mktemp -d target/beta-load-XXXXXXXX)
echo "$report"
echo incomplete >"$report/status"
trap 'if [[ -n ${av:-} ]]; then kill "$av" 2>/dev/null || true; fi' EXIT
date -u +%FT%TZ >"$report/start"
sha256sum "$binary" target/laterstep-test-av.webm >"$report/inputs"
(
    end=$((SECONDS + video))
    while (( SECONDS < end )); do
        python3 scripts/video-sync.py target/laterstep-test-av.webm
    done
    date -u +%FT%TZ >"$report/video-end"
) >"$report/video.log" 2>&1 &
av=$!
bash scripts/stability-run.sh load "$seconds" "$size" >"$report/run.log" 2>&1
wait "$av"
unset av
out=$(grep -m1 "^target/stability-[[:alnum:]]\+$" "$report/run.log")
[[ $out == target/stability-* ]]
python3 scripts/load-report.py "$out" >"$report/cycles.csv"
python3 scripts/stability-report.py "$out/load.csv" >"$report/summary.txt"
awk -F, '$3=="close"{n+=$4} END{print "windows_closed=" n}' "$out/events.csv" >>"$report/summary.txt"
if [[ $size == 100 ]]; then
    awk -F, '$3=="close"{print "soak-return windows=" $4}' "$out/events.csv" >"$report/expected"
    grep '^soak-return windows=' "$out/log" >"$report/observed"
    cmp "$report/expected" "$report/observed"
    echo "workspace_roundtrips=$(wc -l <"$report/observed")" >>"$report/summary.txt"
fi
date -u +%FT%TZ >"$report/end"
echo complete >"$report/status"
