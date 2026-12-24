#!/bin/bash
# Isolate both the PipeWire graph and the nested desktop from user data.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
export PIPEWIRE_RUNTIME_DIR="$work" PIPEWIRE_REMOTE=pipewire-0
export XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache" XDG_DATA_HOME="$work/data"
export LATERSTEP_OUTPUTS=2 LATERSTEP_STATS=1 LATERSTEP_SCALE=1
unset LATERSTEP_SCALES WAYLAND_SOCKET
cleanup() {
    for pid in ${client:-} ${receiver:-} ${server:-} ${daemon:-}; do kill "$pid" 2>/dev/null || true; done
    wait || true
    cat "$work"/*.log
    rm -rf -- "$work"
}
trap cleanup EXIT
pipewire >"$work/pipewire.log" 2>&1 &
daemon=$!
for _ in {1..100}; do [[ -S $work/pipewire-0 ]] && break; sleep .05; done
[[ -S $work/pipewire-0 ]]
for args in "--share Nested-3" "--drm --share Nested-1" "--share"; do
    read -ra options <<<"$args"
    if target/debug/laterstep "${options[@]}" >"$work/rejected" 2>&1; then exit 1; fi
    grep -q -- '--share' "$work/rejected"
done
target/debug/laterstep >"$work/default.log" 2>&1 &
server=$!
for _ in {1..60}; do grep -q ' frames=' "$work/default.log" && break; sleep .05; done
grep -q ' frames=' "$work/default.log"
if pw-link -o | grep -q '^LaterStep-'; then exit 1; fi
kill "$server"
wait "$server"
server=
echo "PASS no default sharing and invalid arguments rejected"
for n in 1 2; do
    log="$work/screen-$n.log"
    target/debug/laterstep --share "Nested-$n" >"$log" 2>&1 &
    server=$!
    for _ in {1..100}; do
        port=$(pw-link -o | grep "^LaterStep-$server:" || true)
        [[ -n $port ]] && break
        kill -0 "$server"
        sleep .05
    done
    [[ -n $port ]]
    for _ in {1..60}; do grep -q ' frames=0 ' "$log" && break; sleep .05; done
    grep -q ' frames=0 ' "$log"
    for phase in idle app; do
        if [[ $phase == app ]]; then
            socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$log")
            [[ $socket =~ ^laterstep-[0-9]+$ ]]
            WAYLAND_DISPLAY=$socket GDK_BACKEND=wayland GSK_RENDERER=cairo zenity --info --text=LaterStep >"$work/zenity" 2>&1 &
            client=$!
            for _ in {1..100}; do grep -Eq '^front_buffer=[1-9]' "$log" && break; sleep .05; done
            grep -Eq '^front_buffer=[1-9]' "$log"
            sleep .4
        fi
        timeout 8 gst-launch-1.0 -q pipewiresrc autoconnect=false num-buffers=3 ! video/x-raw,format=RGBx ! filesink location="$work/raw" &
        receiver=$!
        for _ in {1..100}; do
            dest=$(pw-link -i | grep '^gst-launch-1.0:' || true)
            [[ -n $dest ]] && break
            sleep .05
        done
        pw-link "$port" "$dest"
        wait "$receiver"
        receiver=
        python3 - "$n" "$log" "$work/raw" "$phase" <<'PY'
import pathlib, re, sys
n, log, raw, phase = sys.argv[1:]
w,h = map(int,re.search(r'share node=.* size=(\d+)x(\d+)', pathlib.Path(log).read_text()).groups())
data = pathlib.Path(raw).read_bytes()
assert len(data) == 3*w*h*4, len(data)
frame = data[-w*h*4:]
def pixel(x,y):
    i = 4*(w*y+x)
    return frame[i:i+3]
bg = pixel(w//2,h-10)
corners = [pixel(x,y) != bg for y in (40,h-40) for x in (40,w-40)]
print(n,w,h,bg.hex(),corners)
assert corners == [n=='1',n=='2',phase=='app' and n=='1',False]
print("PASS Nested-"+n,phase, "three frames and expected Clip/Dock position")
PY
    done
    kill "$client"
    wait "$client" || true
    client=
    # Keep a real consumer connected while stopping the stream. Only count
    # buffers here. No screenshots of the lock surface are written.
    timeout 15 gst-launch-1.0 -v pipewiresrc autoconnect=false ! identity silent=false ! fakesink >"$work/receiver" 2>&1 &
    receiver=$!
    for _ in {1..100}; do
        dest=$(pw-link -i | grep '^gst-launch-1.0:' || true)
        [[ -n $dest ]] && break
        sleep .05
    done
    pw-link "$port" "$dest"
    for _ in {1..100}; do
        grep -q 'chain ' "$work/receiver" && break
        sleep .05
    done
    grep -q 'chain ' "$work/receiver"
    kill -0 "$receiver"
    if (( n == 1 )); then
        kill -USR1 "$server"
        reason=requested
    else
        kill -USR2 "$server"
        reason=lock
    fi
    for _ in {1..100}; do
        grep -q "^share stopped: $reason" "$log" && break
        sleep .05
    done
    grep -q "^share stopped: $reason" "$log"
    if [[ $reason == lock ]]; then
        for _ in {1..100}; do
            grep -q '^lock=presented' "$log" && break
            sleep .05
        done
        awk '/^share stopped: lock$/ { stopped=1 }
             /^lock=presented$/ { presented=1; if (!stopped) bad=1 }
             END { exit bad || !presented }' "$log"
    fi
    frames=$(grep -c 'chain ' "$work/receiver")
    sleep .3
    [[ $(grep -c 'chain ' "$work/receiver") == "$frames" ]]
    ports=$(pw-link -o)
    [[ $ports != *LaterStep-* ]]
    kill -0 "$server"
    kill "$receiver" 2>/dev/null || true
    wait "$receiver" || true
    receiver=
    echo "PASS active receiver disconnected: $reason"
    kill "$server"
    wait "$server"
    server=
done
