#!/usr/bin/python3 -I
"""Prepare a private rollback directory or queue settings for the previous version."""
import argparse
import hashlib
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile

backup = runpy.run_path(str(Path(__file__).resolve().parents[1] / "src/backup.py"))
DEB = "laterstep-session.deb"


def run(*args):
    return subprocess.check_output(args, text=True, env={"LC_ALL": "C", "PATH": "/usr/bin:/bin"}).strip()


def inspect(directory, architecture):
    package = directory / DEB
    sums = directory / (DEB + ".sha256")
    if any(f.is_symlink() or not f.is_file() for f in (package, sums)):
        raise ValueError("Missing package or checksum / deb またはチェックサムを確認してください")
    with package.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    if sums.read_text().strip() != f"{digest}  {DEB}":
        raise ValueError("Checksum mismatch / チェックサムが一致しません")
    if (run("dpkg-deb", "-f", package, "Package") != "laterstep-session"
            or run("dpkg-deb", "-f", package, "Architecture") != architecture):
        raise ValueError("Wrong package or architecture / パッケージ名またはアーキテクチャが異なります")
    return run("dpkg-deb", "-f", package, "Version")


def prepare(root, old, new, dest, installed, arch):
    if inspect(old, arch) != installed:
        raise ValueError("Previous deb does not match installed version / 導入済みの版と旧版が異なります")
    version = inspect(new, arch)
    if subprocess.run(["dpkg", "--compare-versions", installed, "lt", version]).returncode:
        raise ValueError("Expected a newer version / 新しい版を指定してください")
    data = backup["snapshot"](root)
    # Use a new private folder. Do not replace an earlier rollback point.
    dest.mkdir(mode=0o700)
    try:
        for name in (DEB, DEB + ".sha256"):
            shutil.copyfile(old / name, dest / name)
        if inspect(dest, arch) != installed:
            raise ValueError("Backup mismatch")
        backup["atomic_text"](dest / "settings.json", data)
    except Exception:
        shutil.rmtree(dest)
        raise
    print(f"Ready / 更新準備完了  {installed} -> {version}")


def restore(root, dest, installed, arch):
    if inspect(dest, arch) != installed:
        raise ValueError("Install the saved version first / 先に保存した旧版へ戻してください")
    path = dest / "settings.json"
    if path.is_symlink() or not path.is_file():
        raise ValueError("Invalid snapshot / 設定の退避ファイルを確認してください")
    data = path.read_text(encoding="utf-8")
    backup["unpack_snapshot"](data)
    backup["snapshot"](root)  # Verify that the current settings can be saved for undo.
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root) as work:
        temp = Path(work) / "pending"
        backup["atomic_text"](temp, data)
        os.link(temp, root / "restore.pending")
    print("Queued for next login / 次回ログイン時の復元を予約しました")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    save = commands.add_parser("prepare")
    save.add_argument("old", type=Path)
    save.add_argument("new", type=Path)
    save.add_argument("dest", type=Path)
    rollback = commands.add_parser("restore")
    rollback.add_argument("dest", type=Path)
    rollback.add_argument("--confirm", required=True, action="store_true")
    args = parser.parse_args()
    if os.geteuid() == 0 or subprocess.run(["pgrep", "-u", str(os.getuid()), "-x", "laterstep"],
                                          stdout=subprocess.DEVNULL).returncode != 1:
        raise ValueError("Log out of LaterStep and run without sudo / LaterStep からログアウトし一般ユーザーで実行してください")
    config = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config")
    root = config / "laterstep"
    if not config.is_absolute() or root.is_symlink() or any(
            os.path.lexists(root / name) for name in ("restore.pending", "restore.in-progress")):
        raise ValueError("Check settings location or pending restore / 設定場所と復元予約を確認してください")
    status, version = run("dpkg-query", "-W", "-f=${db:Status-Status} ${Version}", "laterstep-session").split()
    if status != "installed":
        raise ValueError("LaterStep is not installed / LaterStep が未導入です")
    arch = run("dpkg", "--print-architecture")
    if args.action == "prepare":
        prepare(root, args.old, args.new, args.dest, version, arch)
    else:
        restore(root, args.dest, version, arch)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"Stopped / 中止: {exc}")
