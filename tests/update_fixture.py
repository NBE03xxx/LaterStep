"""Disposable backups shared by the settings smoke test and manual preview."""
import json
import os
from pathlib import Path
import sys

work = Path(sys.argv[1])
if Path.home() != work or Path(os.environ["XDG_STATE_HOME"]) != work / "state":
    raise SystemExit("Expected isolated home and state")
state = work / "state/laterstep/updates"
state.mkdir(parents=True, exist_ok=True)
rows = []
for n in (6, 5, 4):
    path = work / f"LaterStep-rollback-before-0.2.{n}"
    path.mkdir(mode=0o700)
    for name in ("laterstep-session.deb", "laterstep-session.deb.sha256", "settings.json"):
        (path / name).write_text("TEST")
    rows.append([f"2026-12-2{n}", f"0.2.{n}", f"0.2.{n+1}", str(path)])
with (state / "history").open("x") as stream:
    json.dump({"entries": rows}, stream)
