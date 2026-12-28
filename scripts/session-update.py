#!/usr/bin/python3 -I
"""Upgrade signed releases in-session, prepare an offline backup or queue a restore."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
helper = "libexec/laterstep/backup.py" if here.name == "bin" else "src/backup.py"
backup = runpy.run_path(str(here.parent / helper))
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


# The key is pinned here, never trusted just because it accompanied a download.
RELEASE_KEY = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFKEBJksL7dNBNTe6oD8FK24EcnYqKLADF5BZj4TqH6d"


def stage(source, directory, arch):
    directory.mkdir(mode=0o700)
    key = source / "laterstep-release.pub"
    sums = source / "SHA256SUMS"
    sig = source / "SHA256SUMS.sig"
    if any(f.is_symlink() or not f.is_file() for f in (key, sums, sig)):
        raise ValueError("Missing release files / 署名関連ファイルを確認してください")
    if key.read_text().split()[:2] != RELEASE_KEY.split():
        raise ValueError("Unexpected release key / 公開鍵が異なります")
    allowed = directory / "allowed"
    allowed.write_text(f"NBE03xxx {RELEASE_KEY}\n")
    manifest = sums.read_bytes()
    subprocess.run(["/usr/bin/ssh-keygen", "-Y", "verify", "-f", allowed,
                    "-I", "NBE03xxx", "-n", "laterstep-release", "-s", sig],
                   input=manifest, check=True)
    matches = re.findall(r"^([0-9a-f]{64})  (laterstep-session_(0\.2\.[0-9]+)_amd64\.deb)$",
                         manifest.decode(), re.M)
    if len(matches) != 1:
        raise ValueError("Expected one stable 0.2.x deb / 0.2.x の配布版が必要です")
    digest, filename, version = matches[0]
    package = source / filename
    if package.is_symlink() or not package.is_file():
        raise ValueError("Missing release deb / 配布用 deb がありません")
    shutil.copyfile(package, directory / DEB)
    (directory / (DEB + ".sha256")).write_text(f"{digest}  {DEB}\n")
    if inspect(directory, arch) != version:
        raise ValueError("Release version mismatch / 配布版の番号が異なります")
    with tempfile.TemporaryDirectory(dir=directory) as control:
        run("dpkg-deb", "--control", directory / DEB, control)
        if set(os.listdir(control)) - {"control", "md5sums"}:
            raise ValueError("Unexpected package hooks / ログアウト後に更新してください")
    return version


def check_plan(plan, installed, version):
    changes = [line for line in plan.splitlines() if line.startswith(("Inst ", "Conf ", "Remv ", "Purg "))]
    if (len(changes) != 2 or
            not changes[0].startswith(f"Inst laterstep-session [{installed}] ({version} ") or
            not changes[1].startswith(f"Conf laterstep-session ({version} ")):
        raise ValueError("Unexpected APT changes / APT の変更対象を確認してください")


def check_root(root):
    if not root.is_absolute() or root.is_symlink() or any(
            os.path.lexists(root / name) for name in ("restore.pending", "restore.in-progress")):
        raise ValueError("Check settings location or pending restore / 設定場所と復元予約を確認してください")


def installed_version():
    status, version = run("dpkg-query", "-W", "-f=${db:Status-Status} ${Version}", "laterstep-session").split()
    if status != "installed":
        raise ValueError("LaterStep is not installed / LaterStep が未導入です")
    return version


def notify(version):
    lang = os.getenv("LC_ALL") or os.getenv("LC_MESSAGES") or os.getenv("LANG", "")
    message = ("再ログインすると更新が反映されます。" if lang.startswith("ja")
               else "Sign out and back in to use the update.")
    print(f"LaterStep {version}  {message}")
    try:
        subprocess.run(["/usr/bin/notify-send", "-a", "LaterStep", f"LaterStep {version}", message],
                       check=True, timeout=5)
    except (OSError, subprocess.SubprocessError):
        print("Desktop notification unavailable / 通知は端末のみです", file=sys.stderr)


def live(root, args, installed, arch):
    with tempfile.TemporaryDirectory(dir="/tmp") as temp:
        work = Path(temp)
        old, new = work / "old", work / "new"
        if stage(args.old, old, arch) != installed:
            raise ValueError("Installed version mismatch / 旧版が導入済みの版と異なります")
        version = stage(args.new, new, arch)
        apt = ["/usr/bin/apt-get", "--no-remove", "install", new / DEB]
        check_plan(run(apt[0], "-s", *apt[1:]), installed, version)
        parent = work if args.check_only else Path.home()
        dest = parent / f"LaterStep-rollback-before-{version}"
        if os.path.lexists(dest):
            dest = parent / f"{dest.name}-{work.name}"
        prepare(root, old, new, dest, installed, arch)
        if not args.check_only:
            print(f"Backup / 退避先  {dest}", flush=True)
        check_root(root)
        if backup["snapshot"](root) != (dest / "settings.json").read_text(encoding="utf-8"):
            raise ValueError("Settings changed / 設定が変更されたため再試行してください")
        if args.check_only:
            print("PASS preflight / 事前確認のみ完了")
            return
        subprocess.run(["/usr/bin/sudo", *apt], check=True)
        if installed_version() != version or run("dpkg", "-V", "laterstep-session"):
            raise ValueError("Check installation / 導入状態を確認してください")
        subprocess.run(["/usr/bin/laterstep-check"], check=True)
        notify(version)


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
    upgrade = commands.add_parser("live")
    upgrade.add_argument("old", type=Path)
    upgrade.add_argument("new", type=Path)
    upgrade.add_argument("--check-only", action="store_true")
    args = parser.parse_args()
    if os.geteuid() == 0:
        raise ValueError("Run without sudo / 一般ユーザーで実行してください")
    if args.action != "live" and subprocess.run(
            ["pgrep", "-u", str(os.getuid()), "-x", "laterstep"], stdout=subprocess.DEVNULL).returncode != 1:
        raise ValueError("Log out of LaterStep / LaterStep からログアウトしてください")
    root = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config") / "laterstep"
    check_root(root)
    version = installed_version()
    arch = run("dpkg", "--print-architecture")
    if args.action == "live":
        live(root, args, version, arch)
    elif args.action == "prepare":
        prepare(root, args.old, args.new, args.dest, version, arch)
    else:
        restore(root, args.dest, version, arch)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"Stopped / 中止: {exc}")
