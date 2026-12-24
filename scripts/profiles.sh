#!/bin/bash
# Test profile writes only against a private D-Bus session.
set -euo pipefail
cd "$(dirname "$0")/.."
dbus-run-session -- bash -eu -c '
    work=$(mktemp -d /tmp/laterstep-profiles.XXXXXXXX)
    /usr/bin/python3 tests/profiles.py >"$work/ready" &
    server=$!
    trap "kill $server 2>/dev/null || true; rm -rf -- $work" EXIT
    for _ in {1..100}; do
        [[ -s $work/ready ]] && break
        kill -0 "$server"
        sleep .05
    done
    grep -qx ready "$work/ready"
    LATERSTEP_MOCK_PROFILES=1 cargo test --locked private_profile_service -- --ignored
'
