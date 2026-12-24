#!/bin/bash
set -eu
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work"
mkdir -p "$work/laterstep"
pins="$work/laterstep/pins"
for scope in 0 4; do
    printf '%s org.gnome.TextEditor\n%s org.gnome.Calculator\n' "$scope" "$scope"
done > "$pins"
timeout 150s target/debug/laterstep >"$work/log" || test "$?" = 124
cat "$work/log"
cat "$pins"
for scope in 0 4; do
    grep -q "^reorder scope=$scope " "$work/log"
done
echo 'PASS mouse reorder Dock and Clip'
