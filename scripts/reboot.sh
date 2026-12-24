#!/bin/bash
# Private bus and display. Only the smoke build accepts nested reboot requests.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
unset WAYLAND_DISPLAY WAYLAND_SOCKET LATERSTEP_SESSION LATERSTEP_TRAY
export XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_STATE_HOME="$work/state" GSETTINGS_BACKEND=memory
export LATERSTEP_SMOKE=1 LATERSTEP_REBOOT_TEST=1
xvfb-run -a -s '-screen 0 1440x900x24' dbus-run-session -- /usr/bin/python3 - <<'PY'
import subprocess as sp
import time
from Xlib import X, XK, display
from Xlib.ext import xtest

name = "org.gnome.SessionManager"
call = ["gdbus", "call", "--session", "--dest", name, "--object-path",
        "/org/gnome/SessionManager", "--method", name + ".Reboot"]
d = display.Display()

def click(x, y):
    xtest.fake_input(d, X.MotionNotify, x=x, y=y)
    xtest.fake_input(d, X.ButtonPress, 1)
    xtest.fake_input(d, X.ButtonRelease, 1)
    d.sync()

def request():
    xtest.fake_input(d, X.MotionNotify, x=100, y=100)
    d.sync()
    time.sleep(.1)
    proc = sp.Popen(call, stdout=sp.PIPE, stderr=sp.PIPE)
    time.sleep(.35)
    assert proc.poll() is None
    return proc

server = sp.Popen(["target/laterstep-smoke"], stdout=sp.PIPE, text=True)
try:
    sp.run(["gdbus", "wait", "--session", "--timeout", "5", name], check=True)
    pending = request()
    duplicate = sp.run(call, capture_output=True, timeout=3)
    assert b".Busy" in duplicate.stderr
    click(640, 415)
    assert b".Cancelled" in pending.communicate(timeout=3)[1]
    pending = request()
    click(50, 300)
    assert b".Cancelled" in pending.communicate(timeout=3)[1]
    pending = request()
    # Xvfb has no window manager to focus the nested compositor.
    d.screen().root.query_pointer().child.set_input_focus(X.RevertToParent, X.CurrentTime)
    escape = d.keysym_to_keycode(XK.string_to_keysym("Escape"))
    xtest.fake_input(d, X.KeyPress, escape)
    xtest.fake_input(d, X.KeyRelease, escape)
    d.sync()
    assert b".Cancelled" in pending.communicate(timeout=3)[1]
    pending = request()
    pending.terminate()
    pending.wait(timeout=3)
    time.sleep(.3)
    click(640, 445)
    pending = request()
    click(640, 445)
    assert pending.communicate(timeout=3)[0].strip() == b"()"
finally:
    server.terminate()
    output = server.communicate(timeout=4)[0]
assert output.splitlines().count("power-test=reboot") == 1, output
print("PASS Reboot D-Bus request, duplicate, cancel, outside, Escape, disconnect and simulated confirmation")
PY
