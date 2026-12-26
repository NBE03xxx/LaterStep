"""Local snapshots. No commands, paths or external archives are accepted."""
import hashlib
import json
import os
from pathlib import Path
import tempfile

CONFIG_FILES = ("appearance.ini", "pins", "windows.conf", "input.conf", "idle.conf", "session.conf", "muted-banners", "login-apps.conf")


def atomic_text(path, text):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, encoding="utf-8", mode="w") as f:
        try:
            f.write(text)
            f.flush()
            os.fsync(f.fileno())
            os.replace(f.name, path)
        finally:
            Path(f.name).unlink(missing_ok=True)


def snapshot(root):
    files = {}
    for name in CONFIG_FILES:
        path = root / name
        if path.is_symlink():
            raise ValueError("link")
        files[name] = path.read_text(encoding="utf-8") if path.exists() else None
    payload = json.dumps(files, ensure_ascii=False)
    return hashlib.sha256(payload.encode()).hexdigest() + "\n" + payload


def unpack_snapshot(data):
    digest, payload = data.split("\n", 1)
    if hashlib.sha256(payload.encode()).hexdigest() != digest:
        raise ValueError("checksum")
    files = json.loads(payload)
    # Older snapshots predate manual launchers. Preserve the current list.
    legacy = isinstance(files, dict) and set(files) == set(CONFIG_FILES) - {"login-apps.conf"}
    if not isinstance(files, dict) or (not legacy and set(files) != set(CONFIG_FILES)):
        raise ValueError("unknown settings")
    if not all(v is None or isinstance(v, str) for v in files.values()):
        raise ValueError("invalid data")
    return files


def install_snapshot(root, files):
    for name in CONFIG_FILES:
        if name not in files:
            continue
        if files[name] is None:
            (root / name).unlink(missing_ok=True)
        else:
            atomic_text(root / name, files[name])


def queue_restore(root, data):
    unpack_snapshot(data)
    pending = root / "restore.pending"
    if pending.exists():
        raise FileExistsError("restore already queued")
    # A previous commit may have finished just before marker cleanup.
    (root / "restore.in-progress").unlink(missing_ok=True)
    atomic_text(pending, data)


def apply_pending(root):
    pending = root / "restore.pending"
    files = unpack_snapshot(pending.read_text(encoding="utf-8"))
    undo = root / "before-restore.json"
    # Preserve the original rollback point across interrupted writes.
    if not (root / "restore.in-progress").exists():
        atomic_text(undo, snapshot(root))
        atomic_text(root / "restore.in-progress", "1")
    original = unpack_snapshot(undo.read_text(encoding="utf-8"))
    try:
        install_snapshot(root, files)
        (root / "resume.conf").unlink(missing_ok=True)
    except OSError:
        install_snapshot(root, original)
        raise
    # Commit before clearing the marker. A retry must never replace the undo
    # snapshot with settings that were just restored.
    pending.unlink()
    (root / "restore.in-progress").unlink()
