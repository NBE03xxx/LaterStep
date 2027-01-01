"""Observe only compositor state, PipeWire ports and sleep timing on a test VT."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def record(message):
    print(message, flush=True)


def command(*args):
    return subprocess.check_output(args, stdin=subprocess.DEVNULL, text=True, timeout=4)


def ports():
    return any(line.startswith(f"LaterStep-{pid}:") for line in command("pw-link", "-o").splitlines())


def inhibited():
    data = command("busctl", "--system", "--json=short", "call",
                   "org.freedesktop.login1", "/org/freedesktop/login1",
                   "org.freedesktop.login1.Manager", "ListInhibitors")
    return any(row[0] == "sleep" and row[1] == "LaterStep" and row[3] == "delay"
               and row[4] == os.getuid() and row[5] == pid
               for row in json.loads(data)["data"][0])


def suspended_seconds():
    return time.clock_gettime(time.CLOCK_BOOTTIME) - time.monotonic()


def state():
    os.kill(pid, 0)
    return log.read_text(errors="replace").splitlines()


def wait_for(marker):
    while marker not in state():
        time.sleep(.1)


def check_share():
    for _ in range(100):
        if ports():
            record("share port=live")
            break
        time.sleep(.1)
    else:
        raise SystemExit("share port=missing")
    wait_for("lock=presented")
    if ports() or "lock=unlocked" in state() or "share stopped: lock" not in state():
        raise SystemExit("share stop unconfirmed")
    record("share port=gone-while-locked")
    wait_for("lock=unlocked")
    if ports():
        raise SystemExit("share unexpectedly resumed")
    record("share port=gone-after-unlock")


def verify_auto(lines, before):
    start = "sleep=prepare locked=false"
    end = "sleep=returned locked=true"
    visible = next((s for s in lines if s.startswith("sleep=shield-visible slept_ms=")), None)
    if not visible or not all(s in lines for s in [start, "lock=shielded", end]):
        raise SystemExit("sleep=missing-auto-lock")
    if not lines.index(start) < lines.index("lock=shielded") < lines.index(visible) < lines.index(end):
        raise SystemExit("sleep=unexpected-order")
    if abs(int(visible.split("=")[-1]) - before * 1000) > 100:
        raise SystemExit("sleep=late-shield")
    record("sleep=automatic-shield-before-suspend")


def verify_shared_sleep(lines):
    ordered = ["sleep=prepare locked=false", "share stopped: sleep", "lock=shielded",
               "sleep=returned locked=true", "resume=ready", "lock=unlocked"]
    if [s for s in lines if s in ordered] != ordered or any(
            s.startswith(("resume=unavailable", "lock failed:", "lock=retry", "resume=restart"))
            for s in lines):
        raise SystemExit("share=unexpected-lock-sequence")


def check_sleep(mode):
    shared = mode == "share-lid"
    lid = mode in ("lid", "share-lid")
    auto = lid or mode == "auto"
    if auto:
        for _ in range(100):
            if any(line.startswith("DRM connected ") for line in state()):
                break
            time.sleep(.1)
        else:
            raise SystemExit("sleep=no-output")
        time.sleep(5)
    else:
        wait_for("lock=presented")
        wait_for("lock=surface")
    if not inhibited():
        raise SystemExit("sleep=no-delay-inhibitor")
    record("sleep=inhibitor-confirmed")
    before = suspended_seconds()
    vt = Path("/sys/class/tty/tty0/active")
    lines = state()
    if (vt.read_text().strip() != sys.argv[4] or "lock=unlocked" in lines
            or (auto and any(s.startswith(("lock=", "sleep=")) for s in lines))):
        raise SystemExit("sleep=cancelled")
    if shared:
        if not ports():
            raise SystemExit("share port=missing")
        record("share port=live")
    if lid:
        record("sleep=waiting-for-lid")
    else:
        record("sleep=requested-unlocked" if auto else "sleep=requested-while-locked")
        command("systemctl", "--no-ask-password", "--check-inhibitors=yes", "suspend")
    for _ in range(900 if lid else 200):
        duration = suspended_seconds() - before
        if duration > .5:
            record(f"sleep=resume seconds={duration:.2f}")
            if auto:
                for _ in range(50):
                    if "sleep=returned locked=true" in state():
                        break
                    time.sleep(.1)
                verify_auto(state(), before)
            if "lock=unlocked" in state():
                raise SystemExit("sleep=early-unlock")
            if shared:
                if ports():
                    raise SystemExit("share port=still-live")
                record("share port=gone-while-locked")
            record("sleep=still-locked")
            wait_for("lock=unlocked")
            lines = state()
            if not {"lock=surface", "resume=surface"}.intersection(lines):
                raise SystemExit("sleep=missing-lock-surface")
            if shared:
                verify_shared_sleep(lines)
                if ports():
                    raise SystemExit("share unexpectedly resumed")
                record("share port=gone-after-unlock")
            record("sleep=unlocked-after-resume")
            return
        time.sleep(.1)
    raise SystemExit("sleep=no-suspend-observed")


if __name__ == "__main__":
    pid = int(sys.argv[2])
    log = Path(sys.argv[3])
    if sys.argv[1] == "share":
        check_share()
    elif sys.argv[1] in ("sleep", "auto", "lid", "share-lid"):
        check_sleep(sys.argv[1])
