#!/bin/bash
# Exercise actual GTK settings windows under LaterStep, with disposable settings.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work/cache" XDG_STATE_HOME="$work/state"
export GSETTINGS_BACKEND=memory GSK_RENDERER=cairo LATERSTEP_SMOKE=1 LATERSTEP_SETTINGS_BAR_TEST=1
mkdir -p "$work/laterstep"
for scale in 1 1.6; do
    left=false
    if [[ $scale != 1 ]]; then left=true; fi
    printf '[Desktop]\nLeft=%s\nButtonStyle=maker\n[Appearance]\nTheme=Default\nDarkPalette=graphite\n' "$left" >"$work/laterstep/appearance.ini"
    LATERSTEP_SCALE=$scale timeout -k 2 15 target/laterstep-smoke | tee "$work/log"
    grep -q '^PASS settings title actions' "$work/log"
done
