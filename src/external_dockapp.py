"""API 1 manifest reader. Shared by the pin editor and the isolated helper."""
import hashlib
import os
from pathlib import Path
import re
import shlex
import stat
import tomllib


def dockapp_root():
    return Path(os.getenv("XDG_DATA_HOME") or Path.home() / ".local/share") / "laterstep/dockapps"


def manifest(folder):
    if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,63}", folder.name) or folder.is_symlink():
        raise ValueError
    path = folder / "dockapp.toml"
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError
    with path.open("rb") as stream:
        raw = stream.read(16385)
    if len(raw) > 16384:
        raise ValueError
    data = tomllib.loads(raw.decode())
    info = data["DockApp"]
    permissions = data.get("Permissions", {})
    if (not isinstance(info, dict) or type(info.get("API")) is not int or info["API"] != 1
            or not isinstance(permissions, dict) or set(permissions) - {"PickColor"}
            or set(data) - {"DockApp", "Permissions"}):
        raise ValueError
    name, exe, icon = info["Name"], info["Exec"], info.get("Icon", "")
    pick = permissions.get("PickColor", False)
    if (type(pick) is not bool or not isinstance(name, str) or not name.isprintable()
            or not 0 < len(name.strip()) <= 64 or not isinstance(exe, str)
            or not exe.isprintable() or not isinstance(icon, str)):
        raise ValueError
    argv = shlex.split(exe)
    if not argv or not argv[0]:
        raise ValueError
    if icon:
        if not re.fullmatch(r"[\w.-]+\.(svg|png|jpg|xpm)", icon) or (folder / icon).is_symlink() or not (folder / icon).is_file():
            raise ValueError
        icon = str(folder / icon)
    token = f"@external:{folder.name}:{int(pick)}:{hashlib.sha256(raw).hexdigest()}"
    return token, name, argv, icon, pick


def discover_dockapps():
    result = {}
    try:
        for folder in dockapp_root().iterdir():
            try:
                token, name, argv, icon, pick = manifest(folder)
                result[token] = (name, argv, icon, pick)
            except (KeyError, ValueError, OSError, RecursionError):
                continue
    except OSError:
        pass
    return dict(sorted(result.items()))
