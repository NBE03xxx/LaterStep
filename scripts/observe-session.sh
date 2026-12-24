#!/bin/bash
# Start inside the guest, as the user logged into the graphical session.
set -euo pipefail
umask 077
cd "$(dirname "$0")"
case ${1:-} in
    laterstep|gnome-shell) name=$1 ;;
    *) echo "Usage: $0 laterstep|gnome-shell [seconds [interval]]" >&2; exit 2 ;;
esac
seconds=${2:-28800}
interval=${3:-10}
[[ $seconds =~ ^[1-9][0-9]{0,6}$ && $interval =~ ^[1-9][0-9]{0,6}$ && $interval -le $seconds ]] || exit 2
mapfile -t pids < <(pgrep -u "$UID" -x "$name")
if (( ${#pids[@]} != 1 )); then
    echo "Expected one $name process for this user" >&2
    exit 1
fi
pid=${pids[0]}
test -r "/proc/$pid/smaps_rollup"
root=${XDG_STATE_HOME:-$HOME/.local/state}/laterstep-observe
mkdir -p "$root"
dir=$(mktemp -d "$root/$name-XXXXXXXX")
unit="laterstep-observe-${dir##*/}"
echo "$dir"
printf 'process=%s\nseconds=%s\ninterval=%s\nkernel=%s\nstart_utc=%s\nunit=%s\n' \
    "$name" "$seconds" "$interval" "$(uname -r)" "$(date -u +%FT%TZ)" "$unit" >"$dir/info"
cp sample-process.py stability-report.py "$dir/"
echo incomplete >"$dir/status"
# Positional parameters are expanded by the service shell.
# shellcheck disable=SC2016
systemd-run --user --expand-environment=no --collect --unit="$unit" --working-directory="$dir" \
    --property=UMask=0077 /bin/bash -ec '
    test "$(cat "/proc/$1/comm")" = "$2"
    python3 sample-process.py "$1" --seconds "$3" --interval "$4" >samples.csv
    python3 stability-report.py samples.csv >summary.txt
    test "$(wc -l <samples.csv)" -eq "$(( ($3 + $4 - 1) / $4 + 2 ))"
    date -u +end_utc=%FT%TZ >>info
    echo complete >status.tmp
    mv status.tmp status
' -- "$pid" "$name" "$seconds" "$interval"
