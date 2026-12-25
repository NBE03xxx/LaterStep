#!/bin/bash
# Chromium on a private XWayland display, with a disposable profile.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'for pid in ${terminal:-} ${client:-} ${server:-}; do kill "$pid" 2>/dev/null || true; done; rm -rf -- "$work"' EXIT
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
session_runtime=$XDG_RUNTIME_DIR
unset DISPLAY XAUTHORITY
export HOME=$work XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache XDG_RUNTIME_DIR=$work
cat > "$work/test.html" <<'HTML'
<!doctype html><title>WheelTest</title>
<style>body{margin:0;display:flex}div{width:50%;height:100vh;overflow:auto}section{height:6000px}</style>
<div><section>History</section></div><div><section>Conversation</section></div>
<script>
const panes = [...document.querySelectorAll('div')];
for (const pane of panes) pane.onscroll = () => {
    if (panes.every(p => p.scrollTop > 0)) document.title = "WheelTest-PASS";
};
</script>
HTML
mode=browser
if [[ ${1:-} == copy || ${1:-} == ptyxis ]]; then
    mode=$1
    cat > "$work/test.html" <<'HTML'
<!doctype html><meta charset="UTF-8"><title>CopyTest</title>
<style>body{margin:0;display:grid;place-items:center;height:100vh;font:30px sans-serif}</style>
<span>LaterStep日本語</span>
<script>
const text=document.querySelector("span");
window.onfocus=()=>getSelection().selectAllChildren(text);
window.onfocus();
document.onpaste=e=>{
    e.preventDefault();
    const value=e.clipboardData.getData("text/plain");
    if((text.isContentEditable ? value.trimEnd() : value)===text.textContent) document.title="CopyTest-PASS";
};
</script>
HTML
fi
if [[ $mode == ptyxis ]]; then sed -i "s/<span>/<span contenteditable autofocus>/" "$work/test.html"; fi
vblank_mode=0 LATERSTEP_SMOKE=1 LATERSTEP_SCROLL_TEST=$mode timeout -k 2 20s target/laterstep-smoke >"$work/log" &
server=$!
for i in {1..100}; do grep -q '^X11_LISTEN=' "$work/log" && break; sleep .05; done
DISPLAY=$(sed -n 's/^X11_LISTEN=//p' "$work/log")
auth=("$work"/laterstep-x11-*/Xauthority)
[[ $DISPLAY =~ ^:[0-9]+$ && -s ${auth[0]} ]]
DISPLAY="$DISPLAY" XAUTHORITY="${auth[0]}" "${BROWSER_BIN:-google-chrome}" --ozone-platform=x11 \
    --password-store=basic --disable-background-networking --disable-sync --no-first-run --no-default-browser-check \
    --user-data-dir="$work/profile" --app="file://$work/test.html" &
client=$!
if [[ $mode == ptyxis ]]; then
    socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log")
    [[ $socket =~ ^laterstep-[0-9]+$ ]]
    printf "LaterStep日本語\n" >"$work/sample"
    WAYLAND_DISPLAY="$work/$socket" XDG_RUNTIME_DIR="$session_runtime" GDK_BACKEND=wayland GSETTINGS_BACKEND=memory GSK_RENDERER=cairo \
        ptyxis --standalone -- /bin/sh -c 'cat "$1"; exec /bin/sleep 20' sh "$work/sample" &
    terminal=$!
fi
if [[ $mode == copy ]]; then
    DISPLAY="$DISPLAY" XAUTHORITY="${auth[0]}" GDK_BACKEND=x11 timeout 10 python3 - <<'PYTHON'
import gi, time
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk
clip = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
for _ in range(80):
    if clip.wait_for_text() == "LaterStep日本語":
        print("PASS paste from X11")
        break
    time.sleep(.1)
else:
    raise SystemExit("X11 clipboard not updated")
PYTHON
fi
wait "$server"
unset server
grep '^PASS XWayland Chromium ' "$work/log"
