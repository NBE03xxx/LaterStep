#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work" XDG_STATE_HOME="$work"
export GSETTINGS_BACKEND=memory GSK_RENDERER=cairo LATERSTEP_SMOKE=1
unset LATERSTEP_SESSION LATERSTEP_TRAY
export LATERSTEP_PIN_EDIT_TEST="$work/image.svg"
printf '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><circle cx="16" cy="16" r="12" fill="navy"/></svg>' >"$LATERSTEP_PIN_EDIT_TEST"
if [[ -d target/dockapp-deps/usr ]]; then
    export PATH="$PWD/target/dockapp-deps/usr/bin:$PATH"
    export PYTHONPATH="$PWD/target/dockapp-deps/usr/lib/python3/dist-packages"
fi
XDG_CONFIG_HOME="$work/drawer" LATERSTEP_DRAWER_TEST=1 timeout -k 2 18 target/laterstep-smoke | tee "$work/drawer.log"
grep -q "^PASS drawer" "$work/drawer.log"
timeout -k 2 18 target/laterstep-smoke | tee "$work/log"
grep -q '^PASS pin editor' "$work/log"
grep -Fq '[Clip1 example]' "$work/laterstep/pin-options.ini"
grep -Fq '[Dock example]' "$work/laterstep/pin-options.ini"
! grep -Fq 'wmclock' "$work/laterstep/pin-options.ini"
# Fit all eight pins and the status area on the same page.
printf '[Appearance]\nIconSize=48\n' >"$work/laterstep/appearance.ini"
LATERSTEP_INSTRUMENT_TEST=1 timeout -k 2 25 target/laterstep-smoke | tee "$work/native.log"
grep -q '^PASS timer expiry' "$work/native.log"
printf '[Background]\nDefault=solid|336699|336699|\n' >"$work/laterstep/appearance.ini"
XDG_DATA_HOME="$work/data" LATERSTEP_EXTERNAL_TEST=builtin timeout -k 2 16 target/laterstep-smoke | tee "$work/builtin.log"
grep -q '^PASS builtin DockApp' "$work/builtin.log"
mkdir -p "$work/data/laterstep/dockapps"
cp -R examples/dockapps/eyedropper "$work/data/laterstep/dockapps/"
XDG_DATA_HOME="$work/data" LATERSTEP_EXTERNAL_TEST=1 timeout -k 2 16 target/laterstep-smoke | tee "$work/picker.log"
grep -q '^PASS external DockApp' "$work/picker.log"
unset LATERSTEP_PIN_EDIT_TEST
LATERSTEP_PIN_MENU_TEST=1 bash scripts/rootless.sh lazy
