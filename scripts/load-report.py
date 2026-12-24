"""Check GTK cycles and summarize the steady open and closed windows."""
import csv
from pathlib import Path
from statistics import median
import sys

root = Path(sys.argv[1])
with (root / "load.csv").open() as stream:
    samples = list(csv.DictReader(stream))
with (root / "events.csv").open() as stream:
    events = list(csv.DictReader(stream))
if not samples:
    sys.exit("empty process sample series")
duration = round(float(samples[-1]["elapsed_s"]))
if not events or events[0]["windows"] not in ("20", "100"):
    sys.exit("missing initial batch")
sizes = [int(events[0]["windows"])] * ((duration - 50) // 10) + [10, 30, 60, 100]
if duration < 60 or len(events) != 3 * len(sizes):
    sys.exit("incomplete load run")

# Ignore the first/last second around transitions. Both clocks start at launch.
rows = []
for i, size in enumerate(sizes):
    batch = events[3*i:3*i+3]
    for event, name in zip(batch, ("open", "draw", "close")):
        if (event["event"] != name or int(event["batch"]) != i+1
                or int(event["windows"]) != size
                or int(event["drawn"]) != (0 if name == "open" else size)):
            sys.exit(f"invalid batch {i+1}")
    begin, drawn, closed = [float(e["elapsed_s"]) for e in batch]
    if not i*10 <= begin <= drawn <= closed < (i+1)*10:
        sys.exit(f"invalid timing at batch {i+1}")
    for state, start, end in (("open", drawn, closed), ("closed", closed, (i+1)*10)):
        group = [s for s in samples if start + .5 < float(s["elapsed_s"]) < end - .5]
        if not group:
            sys.exit(f"no samples for {state} batch {i+1}")
        rows.append((i+1, size, state, round((drawn-begin)*1000),
                     *(median(int(s[k]) for s in group)
                       for k in ("pss_kib", "rss_kib", "fds", "threads"))))
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["batch", "windows", "state", "draw_ms", "pss_kib", "rss_kib", "fds", "threads"])
writer.writerows(rows)
