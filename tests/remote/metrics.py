"""Linux-only measurements for the private Xvfb RDP regression test."""
from pathlib import Path
import re
import subprocess
import time
import psutil
from Xlib import X


def listening():
    return [s.laddr.ip for s in psutil.net_connections(kind="tcp")
            if s.status == psutil.CONN_LISTEN and s.laddr.port == 43389]


def counters(path=None):
    output = subprocess.check_output(
        ["ss", "-Htin", "state", "established", "sport", "=", ":43389"], text=True)
    counts = re.findall(r"\bbytes_sent:(\d+)", output)
    assert len(counts) == 1
    retries = re.findall(r"\bbytes_retrans:(\d+)", output)
    result = [int(counts[0]), int(retries[0]) if retries else 0]
    if path:
        result.extend(map(int, Path(path + ".counts").read_text().split()))
    return result


def sample(server, client, stage, screen, seconds=10, path=None):
    time.sleep(1)
    parent = psutil.Process(server.pid)
    # The supervisor starts a new sleep process every 200 ms. Count only
    # processes present throughout the measurement, with unchanged PID identity.
    processes = [parent]
    for p in parent.children(recursive=True):
        try:
            if p.name() != "sleep":
                processes.append(p)
        except psutil.NoSuchProcess:
            continue
    groups = {"server": processes}
    if client:
        groups["client"] = [psutil.Process(client.pid)]
    for group in groups.values():
        for proc in group:
            proc.cpu_percent()
    previous = None
    changes = 0
    sent = counters(path) if client else None
    start = time.monotonic()
    while time.monotonic() - start < seconds:
        if client:
            pixel = screen.screen().root.get_image(320, 250, 1, 1, X.ZPixmap, 0xffffffff).data[:3]
            changes += previous is not None and previous != pixel
            previous = pixel
        time.sleep(.05)
    elapsed = time.monotonic() - start
    if client:
        delta = [v - old for v, old in zip(counters(path), sent)]
        print(stage, "TCP bytes, retransmitted, frames, tiles, encoded bytes", *delta, flush=True)
    for name, group in groups.items():
        group = [proc for proc in group if proc.is_running()]
        assert group and parent.is_running()
        loads = {}
        for proc in group:
            kind = proc.name()
            loads[kind] = loads.get(kind, 0) + proc.cpu_percent()
        cpu = sum(loads.values())
        print(stage, {k: round(v, 1) for k,v in loads.items() if v}, flush=True)
        pss = sum(proc.memory_full_info().pss for proc in group) / 2**20
        print(f"{stage} {name} seconds={elapsed:.2f} processes={len(group)} "
              f"cpu={cpu:.1f}% pss={pss:.1f}MiB", flush=True)
    print(stage, "pixel changes", changes, flush=True)
    if stage == "changing":
        assert changes >= seconds
    elif stage == "idle":
        assert changes == 0
    return processes


def stopped(processes):
    assert not listening()
    _, alive = psutil.wait_procs(processes, timeout=3)
    assert not [p for p in alive if p.status() != psutil.STATUS_ZOMBIE]
    print("PASS no residual listener or sampled server process", flush=True)
