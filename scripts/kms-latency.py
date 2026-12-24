#!/usr/bin/env python3
"""Summarize LATERSTEP_LATENCY logs separately by file, output and input."""
import argparse
from collections import defaultdict
from math import ceil
from pathlib import Path
import re
from statistics import median


def summarize(path):
    samples = defaultdict(list)
    breakdown = defaultdict(list)
    stages = ("dispatch", "handler", "queue", "render", "present")
    for line in path.read_text(errors="replace").splitlines():
        if line.startswith("button="):
            fields = dict(item.split("=", 1) for item in line.split())
            parts = [int(fields[key + "_us"]) for key in stages]
            total = int(fields["total_us"])
            if sum(parts) != total or min(parts) < 0:
                raise SystemExit(f"{path}: inconsistent timing: {line}")
            breakdown[fields["output"], fields["button"]].append((total, parts))
        match = re.fullmatch(r"input=(motion|button) output=(\S+) latency_us=(\d+)", line)
        if match:
            kind, output, us = match.groups()
            samples[output, kind].append(int(us) / 1000)
    if not samples:
        raise SystemExit(f"{path}: no input-to-flip samples")
    for (output, kind), values in sorted(samples.items()):
        values.sort()
        count = len(values)
        p95 = values[ceil(count * 0.95) - 1]
        print(f"{path.name} {output} {kind} n={count} median={median(values):.3f} "
              f"p95={p95:.3f} max={values[-1]:.3f} ms")

    for (output, action), rows in sorted(breakdown.items()):
        total, parts = max(rows)
        detail = " ".join(f"{key}={us/1000:.3f}" for key, us in zip(stages, parts))
        print(f"{path.name} {output} {action} n={len(rows)} "
              f"median={median(t for t, _ in rows)/1000:.3f} "
              f"max={total/1000:.3f} ({detail}) ms")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", type=Path, nargs="+")
    for log in parser.parse_args().logs:
        summarize(log)
