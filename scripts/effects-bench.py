"""Interleave menu effects and renderers. Use the same moving client in every run."""
import csv
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
out = Path(tempfile.mkdtemp(prefix="effects-",dir=root/"target"))
print(out,flush=True)
env=dict(os.environ, XDG_CONFIG_HOME=str(out), LATERSTEP_BENCH_MENU="1")
lib=root/"target/kms-deps/usr/lib/x86_64-linux-gnu"
if lib.is_dir():
    env.update(LD_LIBRARY_PATH=str(lib),LIBRARY_PATH=str(lib),PKG_CONFIG_PATH=str(lib/"pkgconfig"))
env.pop("LATERSTEP_BENCH_CARD",None)
subprocess.run(["cargo","build","--locked","--release","--features","kms"],cwd=root,env=env,check=True)
(out/"laterstep").mkdir()
modes=["off","transparency","blur","both"]
rows=[]
for run in range(3):
    for mode in modes[run:]+modes[:run]:
        trans=str(mode in ("transparency","both")).lower()
        blur=str(mode in ("blur","both")).lower()
        (out/"laterstep/appearance.ini").write_text(f"[Effects]\nMenuTransparency={trans}\nMenuBlur={blur}\n")
        for backend in ("pixman","gpu"):
            result=subprocess.run([root/"target/release/laterstep","--bench-render"],env=dict(env,LATERSTEP_RENDERER=backend),text=True,capture_output=True,check=True)
            (out/f"{run}-{backend}-{mode}.txt").write_text(result.stdout+result.stderr)
            if "menu backdrop:" in result.stderr:
                raise RuntimeError(result.stderr[:200])
            gfx=None
            for line in result.stdout.splitlines():
                if line.startswith("drm-engine-gfx:"):
                    new=int(line.split()[1])
                    if gfx is not None: rows[-1]["gpu_ns"]=new-gfx
                    gfx=None if gfx is not None else new
                if line.startswith("phase="):
                    d=dict(item.split("=") for item in line.split())
                    rows.append(dict(run=run+1,mode=mode,renderer=backend,**d,gpu_ns=""))
with (out/"samples.csv").open("w",newline="") as f:
    w=csv.DictWriter(f,fieldnames=rows[0].keys(),lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
for backend in ("pixman","gpu"):
    for mode in modes:
        for phase in ("move","resize"):
            vals=[r for r in rows if (r["renderer"],r["mode"],r["phase"])==(backend,mode,phase)]
            assert len(vals)==3
            print(backend,mode,phase,*[round(statistics.median(int(r[key] or 0)/div for r in vals),3)
                  for key,div in [('p50_ns',1e6),('p95_ns',1e6),('cpu_us',300000),('pss_kib',1024),('gpu_ns',300e6)]])
