"""Measure only a disposable local client and compositor, never a user's display."""
import os
import statistics
import time

import psutil
from Xlib import X
from Xlib.ext import xtest
from metrics import counters


def measure(server, client, host, screen, keys, color):
    assert not os.getenv("LS_LOCAL_HOST") and host is not None
    root = screen.screen().root
    width, height = map(int, os.environ["LS_VIDEO_SIZE"].split("x"))
    assert (screen.screen().width_in_pixels, screen.screen().height_in_pixels) == (width, height)

    def pixel(x, y):
        return root.get_image(x, y, 1, 1, X.ZPixmap, 0xffffffff).data[:3].hex()

    # Sample the heading bar, accounting for letterboxing on the generated notice.
    factor = min(width / 1280, height / 800)
    end = time.monotonic() + 10
    while pixel(int(width/2 - 330*factor), int(height/2 - 155*factor)) != "725531":
        assert time.monotonic() < end and client.poll() is None
        time.sleep(.025)
    time.sleep(.6)
    keys(host, 64, 50, 27)
    color(screen, "996633")
    time.sleep(1)
    for x in (8, width-9):
        for y in (height//4, height-9):
            assert pixel(x, y) == "996633", "incomplete video"
    parent = psutil.Process(server.pid)
    group = [parent, *parent.children(recursive=True)]
    receiver = psutil.Process(client.pid)
    print("size", os.environ["LS_SOURCE_SIZE"], os.environ["LS_SOURCE_SCALE"],
          os.environ["LS_QUALITY_PRESET"], width, height, flush=True)
    for stage, seconds in (("idle", 3), ("click", 12.6)):
        latency = []
        for proc in group + [receiver]:
            proc.cpu_percent()
        sent = counters()[0]
        start = time.monotonic()
        if stage == "click":
            # Offset each input from the 100 ms video tick, covering ten phases.
            for i in range(20):
                portion, expected = (.75, "996633") if i % 2 else (.25, "3366cc")
                xtest.fake_input(screen, X.MotionNotify, x=int(width*portion), y=int(height*portion))
                screen.sync()
                time.sleep(.05)
                before = time.monotonic()
                xtest.fake_input(screen, X.ButtonPress, 1)
                xtest.fake_input(screen, X.ButtonRelease, 1)
                screen.sync()
                while pixel(320, 250) != expected:
                    assert time.monotonic() - before < 2 and client.poll() is None
                    time.sleep(.005)
                latency.append(1000*(time.monotonic()-before))
                time.sleep(max(0, start + .63*(i+1) - time.monotonic()))
        else:
            time.sleep(seconds)
        elapsed = time.monotonic() - start
        delta = counters()[0] - sent
        cpu = sum(proc.cpu_percent() for proc in group if proc.is_running())
        print(f"{stage} seconds={elapsed:.2f} cpu={cpu:.1f}% client={receiver.cpu_percent():.1f}% "
              f"TCP={delta} bytes", flush=True)
        if latency:
            print(f"click ms median={statistics.median(latency):.1f} max={max(latency):.1f}", flush=True)
    keys(host, 64, 50, 39)
    color(screen, "202020", 4)
    client.wait(timeout=6)
    print("PASS quality", flush=True)
