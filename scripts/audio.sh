#!/bin/bash
# Isolated PipeWire instance with one null sink. Do not use the host audio server.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
export PIPEWIRE_RUNTIME_DIR=$work PIPEWIRE_REMOTE=pipewire-0 XDG_CONFIG_HOME=$work
export XDG_STATE_HOME=$work/state XDG_CACHE_HOME=$work/cache
mkdir -p "$work/pipewire/pipewire.conf.d" "$work/laterstep"
cat >"$work/laterstep/appearance.ini" <<'CONFIG'
[Status]
Volume=true
Battery=false
Bluetooth=false
IME=false
CONFIG
cat >"$work/pipewire/pipewire.conf.d/test.conf" <<'CONF'
context.objects = [
 { factory = adapter args = { factory.name = support.null-audio-sink node.name = laterstep-test media.class = Audio/Sink audio.position = [ FL FR ] } }
 { factory = metadata args = { metadata.name = default } }
]
CONF
pipewire >"$work/log" 2>&1 &
server=$!
cleanup() {
    if [[ -n ${client:-} ]]; then kill "$client" 2>/dev/null || true; fi
    kill "$server" 2>/dev/null || true
    wait "$server" || true
    cat "$work/test.log" 2>/dev/null || true
    rm -rf -- "$work"
}
trap cleanup EXIT
for _ in {1..60}; do [[ -S "$work/pipewire-0" ]] && break; sleep .05; done
test -S "$work/pipewire-0" || { tail -4 "$work/log"; exit 1; }
pw-metadata -n default 0 default.audio.sink '{"name":"laterstep-test"}' Spa:String:JSON
timeout 3 wpctl inspect @DEFAULT_AUDIO_SINK@ | grep -F 'node.name = "laterstep-test"'
LATERSTEP_SMOKE=1 LATERSTEP_DEVICE_TEST=audio vblank_mode=0 timeout -k 2 22 target/laterstep-smoke >"$work/test.log" &
client=$!
stage() {
    for _ in {1..90}; do
        if grep -q "^audio-stage=$1 " "$work/test.log"; then return; fi
        kill -0 "$client"
        sleep .05
    done
    return 1
}
stage 0
timeout 3 wpctl set-volume @DEFAULT_AUDIO_SINK@ 37%
stage 1
timeout 3 wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
stage 2
timeout 3 wpctl set-mute @DEFAULT_AUDIO_SINK@ 0
wait "$client"
client=
grep -q '^PASS external volume' "$work/test.log"
