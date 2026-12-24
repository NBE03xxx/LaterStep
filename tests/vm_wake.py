"""Wake only the disposable guest after QEMU reports entry into S3."""
import json
import os
from pathlib import Path
import select
import socket
import sys
import time

delay_ms = int(os.environ.get("LATERSTEP_VM_WAKE_MS", "2000"))
cycles = int(os.environ.get("LATERSTEP_VM_SLEEP_CYCLES", "1"))
if not (500 <= delay_ms <= 10000 and 1 <= cycles <= 3):
    raise SystemExit("Wake delay must be 500–10000 ms, with 1–3 suspend cycles")

log = Path(sys.argv[2])
with socket.socket(socket.AF_UNIX) as sock:
    for _ in range(200):
        try:
            sock.connect(sys.argv[1])
            break
        except (FileNotFoundError, ConnectionRefusedError):
            time.sleep(.05)
    else:
        raise SystemExit("QMP socket not available")
    end = time.monotonic() + 145
    start = None
    pending = b""
    completed = 0
    while time.monotonic() < end:
        readable, _, _ = select.select([sock], [], [], .25)
        if not readable:
            if log.exists() and "reboot: Power down" in log.read_text(errors="replace"):
                # QEMU can remain running after the guest has halted.
                try:
                    sock.sendall(b'{"execute":"quit"}\n')
                except BrokenPipeError:
                    pass
                break
            continue
        chunk = sock.recv(65536)
        if not chunk:
            break
        pending += chunk
        while b"\n" in pending:
            line, pending = pending.split(b"\n", 1)
            msg = json.loads(line)
            if "QMP" in msg:
                sock.sendall(b'{"execute":"qmp_capabilities"}\n')
            if msg.get("event") == "SUSPEND":
                if start is not None:
                    raise SystemExit("Duplicate SUSPEND")
                print("guest-suspended", flush=True)
                start = time.monotonic()
                time.sleep(delay_ms / 1000)
                sock.sendall(b'{"execute":"system_wakeup"}\n')
            if msg.get("event") == "WAKEUP":
                if start is None:
                    raise SystemExit("WAKEUP without SUSPEND")
                print("guest-wakeup", flush=True)
                print(f"guest-suspend-interval-ms={round(1000 * (time.monotonic() - start))}", flush=True)
                start = None
                completed += 1
    if completed != cycles:
        print(f"Expected {cycles} suspend/wakeup pairs, got {completed}", flush=True)
        sys.exit(1)
