#!/bin/bash
# Query the policy only. Do not run pkexec or a privileged application.
set -euo pipefail
if [[ ${XDG_CURRENT_DESKTOP:-} != LaterStep ]]; then
    echo "Run this in a LaterStep terminal." >&2
    exit 1
fi
mapfile -t agents < <(pgrep -u "$UID" -f '^/usr/libexec/laterstep/polkit-mate-authentication-agent-1$')
if (( ${#agents[@]} != 1 )); then
    echo "Expected one LaterStep agent, found ${#agents[@]}." >&2
    exit 1
fi
pid=$(awk '/^PPid:/ {print $2}' "/proc/${agents[0]}/status")
[[ $(readlink "/proc/$pid/exe") == /usr/libexec/laterstep/laterstep ]] || exit 1
subject="$pid,$(awk '{print $22}' "/proc/$pid/stat"),$UID"
for expected in 3 0; do
    if (( expected == 3 )); then
        echo "1. キャンセルを選びます / Choose Cancel."
    else
        echo "2. 認証画面で認証します / Authenticate in the dialog only."
    fi
    rc=0
    pkcheck --action-id org.freedesktop.policykit.exec --process "$subject" --allow-user-interaction || rc=$?
    if (( rc != expected )); then
        echo "Expected $expected, received $rc." >&2
        exit 1
    fi
done
echo 'PASS cancellation and authentication'
