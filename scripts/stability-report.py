"""Summarize complete single-process sample series, weighting CPU by elapsed time."""
import csv
from pathlib import Path
from statistics import median
import sys


def summarize(path):
    with path.open() as file:
        rows = list(csv.DictReader(file))
    seconds = [float(row["elapsed_s"]) for row in rows]
    if len(rows) < 2 or any(a >= b for a, b in zip(seconds, seconds[1:])):
        raise ValueError(f"{path}: invalid time sequence")
    duration = seconds[-1] - seconds[0]
    cpu = sum(float(row["cpu_pct"]) * (end - start)
              for row, start, end in zip(rows[1:], seconds, seconds[1:])) / duration
    print(path, f"{duration:.1f}s CPU={cpu:.3f}%")
    for field in ("pss_kib", "rss_kib", "fds", "threads", "sleep_s"):
        scale = 1024 if field.endswith("_kib") else 1
        values = [float(row[field]) / scale for row in rows]
        summary = (values[0], min(values), median(values), max(values), values[-1])
        print(field.replace("_kib", "_MiB"), *(f"{x:.2f}" for x in summary))


if __name__ == "__main__":
    if not sys.argv[1:]:
        sys.exit("usage: python3 scripts/stability-report.py FILE.csv ...")
    print("metric first min median max last")
    for filename in sys.argv[1:]:
        summarize(Path(filename))
