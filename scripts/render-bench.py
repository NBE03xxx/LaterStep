"""Alternate renderers, keeping the same scene, resolution and sampling schedule."""
import argparse
import csv
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument("--runs", type=int, default=5)
parser.add_argument("--node", default="/dev/dri/renderD128")
parser.add_argument("--card", help="also time Pixman copying damage into a private DRM dumb buffer")
args = parser.parse_args()
if args.runs < 1:
    parser.error("--runs must be positive")
root = Path(__file__).resolve().parents[1]
env = os.environ.copy()
env.pop("LATERSTEP_BENCH_CARD", None)
env["LATERSTEP_RENDER_NODE"] = args.node
libs = root / "target/kms-deps/usr/lib/x86_64-linux-gnu"
if libs.is_dir():
    for key in ["LIBRARY_PATH", "LD_LIBRARY_PATH", "PKG_CONFIG_PATH"]:
        env[key] = str(libs / "pkgconfig" if key == "PKG_CONFIG_PATH" else libs)
subprocess.run(["cargo", "build", "--locked", "--release", "--features", "kms"],
               cwd=root, check=True, env=env)
out = Path(tempfile.mkdtemp(prefix="render-bench-", dir=root / "target"))
print(out, flush=True)
modes = ["gpu", "pixman"]
if args.card:
    modes.append("copy")
results = {}
rows = []
for i in range(args.runs):
    for mode in modes[i % len(modes):] + modes[:i % len(modes)]:
        settings = dict(env, LATERSTEP_RENDERER="gpu" if mode == "gpu" else "pixman",
                        XDG_CONFIG_HOME=str(out / "config"))
        if mode == "copy":
            settings["LATERSTEP_BENCH_CARD"] = args.card
        text = subprocess.check_output([root / "target/release/laterstep", "--bench-render"],
                                       cwd=root, env=settings, text=True)
        (out / f"{mode}-{i}.txt").write_text(text)
        if mode == "gpu" and not i:
            print(text.splitlines()[0], flush=True)
        init = int(re.search(r"init_us=(\d+)", text)[1])
        idle = int(re.search(r"idle_cpu_us=(\d+)", text)[1])
        for line in text.splitlines():
            if not line.startswith("phase="):
                continue
            d = dict(item.split("=") for item in line.split())
            values = [init/1000, idle, int(d["p50_ns"])/1e6, int(d["p95_ns"])/1e6,
                      int(d["cpu_us"])/int(d["n"])/1000, int(d["pss_kib"])/1024]
            results.setdefault((mode, d["phase"]), []).append(values)
            rows.append(dict(mode=mode, run=i+1, init_us=init, idle_cpu_us=idle, **d))
with (out / "samples.csv").open("w", newline="") as file:
    writer = csv.DictWriter(file, fieldnames=rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
print("mode phase init_ms idle_cpu_us p50_ms p95_ms cpu_ms_per_frame pss_MiB")
for key, samples in results.items():
    if len(samples) != args.runs:
        raise RuntimeError("incomplete measurement")
    print(*key, *(f"{statistics.median(col):.3f}" for col in zip(*samples)))
