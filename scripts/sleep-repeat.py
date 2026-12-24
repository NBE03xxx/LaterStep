"""Passively check three user-initiated suspend cycles on a single display."""
from pathlib import Path
import sys
import time


def sleep_clock():
    return time.clock_gettime(time.CLOCK_BOOTTIME) - time.monotonic()


def check(lines, before, after):
    expected = ["lock=shielded", "lock=surface", "lock=presented",
                "sleep=prepare locked=true", "sleep=shield-visible",
                "sleep=returned locked=true", "lock=unlocked"]
    markers = []
    offsets = []
    for line in lines:
        line = line.strip()
        if line.startswith("sleep=shield-visible slept_ms="):
            offsets.append(int(line.rsplit("=", 1)[1]) / 1000)
            line = "sleep=shield-visible"
        if line.startswith(("lock=", "sleep=", "lock failed:")):
            markers.append(line)
    # Surface commit and compositor presentation can arrive in either order.
    for start in range(0, len(markers), len(expected)):
        if markers[start+1:start+3] == ["lock=presented", "lock=surface"]:
            markers[start+1:start+3] = expected[1:3]
    if markers != expected * 3 or len(offsets) != 3:
        raise ValueError("expected three complete locked cycles")
    if abs(offsets[0] - before) > 0.1:
        raise ValueError("unexpected sleep before first shield")
    durations = [end - start for start, end in zip(offsets, offsets[1:] + [after])]
    if min(durations) < 0.5:
        raise ValueError("missing suspend interval")
    return durations


def observe(proc, log):
    before = sleep_clock()
    snapshots = 0
    unlocked = 0
    due = time.monotonic() + 2
    with log.open(errors="replace") as source:
        while proc.exists():
            for line in source:
                if line.strip() == "lock=unlocked":
                    unlocked += 1
                    due = time.monotonic() + 2
            if snapshots == unlocked and time.monotonic() >= due:
                mem = {s.split(":")[0]: int(s.split()[1])
                       for s in (proc / "smaps_rollup").read_text().splitlines()
                       if s.startswith(("Pss:", "Rss:"))}
                print(f"repeat={unlocked} pss_kib={mem['Pss']} rss_kib={mem['Rss']} "
                      f"fds={len(list((proc / 'fd').iterdir()))}", flush=True)
                snapshots += 1
            time.sleep(.2)
        source.seek(0)
        durations = check(source, before, sleep_clock())
    if snapshots != 4:
        sys.exit("repeat=incomplete-samples")
    for index, seconds in enumerate(durations, 1):
        print(f"repeat={index} suspended_s={seconds:.2f}")


if __name__ == "__main__":
    try:
        observe(Path("/proc") / str(int(sys.argv[1])), Path(sys.argv[2]))
    except (ValueError, OSError, KeyError) as error:
        sys.exit(f"repeat=failed {error}")
