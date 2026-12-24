"""Linux process-only memory and CPU sampling. Never record command lines."""
import argparse
import csv
import os
from pathlib import Path
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument("pid", type=int)
parser.add_argument("--seconds", type=int, default=30)
parser.add_argument("--interval", type=int, default=1)
args = parser.parse_args()
if args.seconds < 1 or not 1 <= args.interval <= args.seconds:
    parser.error("require 1 <= interval <= seconds")
proc = Path("/proc") / str(args.pid)
ticks = os.sysconf("SC_CLK_TCK")
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["elapsed_s", "cpu_pct", "pss_kib", "rss_kib", "fds", "threads", "sleep_s"])
start = time.monotonic()
boot = time.clock_gettime(time.CLOCK_BOOTTIME)
previous = None
for offset in range(0, args.seconds + args.interval, args.interval):
    time.sleep(max(0, start + min(offset, args.seconds) - time.monotonic()))
    stat = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    now = time.monotonic()
    used = (int(stat[11]) + int(stat[12])) / ticks
    if previous is None:
        identity = stat[19]
        cpu = ""
    else:
        if stat[19] != identity:
            sys.exit("PID reused")
        cpu = round(100 * (used - previous) / (now - last), 4)
    last, previous = now, used
    memory = {line.split(":")[0]: int(line.split()[1])
              for line in (proc / "smaps_rollup").read_text().splitlines()
              if line.startswith(("Pss:", "Rss:"))}
    writer.writerow([round(now-start, 3), cpu, memory["Pss"], memory["Rss"],
                     len(list((proc / "fd").iterdir())), stat[17],
                     round(time.clock_gettime(time.CLOCK_BOOTTIME) - boot - (time.monotonic()-start), 2)])
    sys.stdout.flush()
