"""Translate LaterStep versions into ordered local Debian package versions."""
from datetime import datetime, timezone
from pathlib import Path
import os
import re
import tomllib


def local_version(version, epoch):
    match = re.fullmatch(r"(\d+\.\d+\.\d+)(?:-((?:beta|rc)\.\d+))?", version)
    if not match:
        raise ValueError("Expected X.Y.Z, X.Y.Z-beta.N or X.Y.Z-rc.N")
    # dpkg sorts ~local before ~preview. A stable local build must sort after
    # every preview but before the unsuffixed distribution version.
    stage = "preview." + match[2] if match[2] else "stable"
    stamp = datetime.fromtimestamp(epoch, timezone.utc).strftime("%Y%m%d%H%M%S")
    return f"{match[1]}~{stage}~local{stamp}"


if __name__ == "__main__":
    manifest = tomllib.loads(Path("Cargo.toml").read_text())
    print(local_version(manifest["package"]["version"], int(os.environ["SOURCE_DATE_EPOCH"])))
