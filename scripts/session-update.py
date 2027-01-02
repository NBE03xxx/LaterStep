#!/usr/bin/python3 -I
"""Upgrade signed releases in-session, prepare an offline backup or queue a restore."""
import argparse
import fcntl
import hashlib
from contextlib import contextmanager
import http.client
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tempfile
import urllib.error

here = Path(__file__).resolve().parent
helper = "libexec/laterstep/backup.py" if here.name == "bin" else "src/backup.py"
backup = runpy.run_path(str(here.parent / helper))
updates = runpy.run_path(str(here.parent / helper).replace("/backup.py", "/updates.py"))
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
    version = run("dpkg-deb", "-f", package, "Version")
    target = run("dpkg-deb", "-f", package, "X-LaterStep-Platform")
    check_target(version, target)
    return version


def check_target(version, target):
    # Releases through 0.2.10 and the first Debian trial predate this field.
    import platform
    system = platform.freedesktop_os_release()
    host = (system.get("ID"), system.get("VERSION_ID"))
    debian = version.endswith("+deb13")
    expected = ("debian", "13") if debian else ("ubuntu", "26.04")
    if (host != expected or (target and target != "-".join(expected))
            or (not target and version.startswith(("0.3.", *updates["RDP_SERIES"])))):
        raise ValueError("Package target mismatch / この OS 用のパッケージではありません")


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


def stage(source, directory, arch, with_rdp=False):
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
    pattern = updates["VERSION"].pattern
    matches = re.findall(rf"^([0-9a-f]{{64}})  (laterstep-session_({pattern})_amd64\.deb)$",
                         manifest.decode(), re.M)
    if len(matches) != 1:
        raise ValueError("Expected one stable deb / 0.2〜0.5 系の本体の正式版 deb が1件必要です")
    digest, filename, version = matches[0]
    if sum("  laterstep-session_" in line for line in manifest.decode().splitlines()) != 1:
        raise ValueError("Duplicate or mixed desktop packages")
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
    if with_rdp:
        name = f"laterstep-rdp_{version}_amd64.deb"
        rows = [row for row in manifest.decode().splitlines() if "  laterstep-rdp_" in row]
        if (not version.startswith(updates["RDP_SERIES"]) or len(rows) != 1
                or not re.fullmatch(r"[0-9a-f]{64}  " + re.escape(name), rows[0])
                or run("dpkg-deb", "-f", directory / DEB, "Provides") != ABI):
            raise ValueError("Missing, mixed or incompatible RDP release")
        original = source / name
        if original.is_symlink() or not original.is_file():
            raise ValueError("Missing RDP package")
        addon = directory / "laterstep-rdp.deb"
        shutil.copyfile(original, addon)
        with addon.open("rb") as file:
            if hashlib.file_digest(file, "sha256").hexdigest() != rows[0][:64]:
                raise ValueError("RDP checksum mismatch")
        for field, value in (("Package", RDP), ("Architecture", arch), ("Version", version),
                             ("X-LaterStep-Platform", "ubuntu-26.04")):
            if run("dpkg-deb", "-f", addon, field) != value:
                raise ValueError("Invalid RDP " + field)
        if ABI not in [d.strip() for d in run("dpkg-deb", "-f", addon, "Depends").split(",")]:
            raise ValueError("Invalid RDP ABI")
        with tempfile.TemporaryDirectory(dir=directory) as control:
            run("dpkg-deb", "--control", addon, control)
            if set(os.listdir(control)) - {"control", "md5sums"}:
                raise ValueError("Unexpected RDP package hooks")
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
    status = run("dpkg-query", "-W", "-f=${db:Status-Status} ${Version}", "laterstep-session")
    version = updates["package_version"](status)
    if version is None:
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


def apt_plan(package, installed, version):
    apt = ["/usr/bin/apt-get", "--no-remove", "install", package]
    check_plan(run(apt[0], "-s", *apt[1:]), installed, version)
    return apt


def expose_package(directory):
    # Only the public, verified deb is readable by _apt. No settings here.
    (directory / DEB).chmod(0o644)
    directory.chmod(0o711)
    directory.parent.chmod(0o711)


def release_names(version, with_rdp):
    if not updates["VERSION"].fullmatch(version):
        raise ValueError("Unexpected version")
    files = ["SHA256SUMS", "SHA256SUMS.sig", "laterstep-release.pub",
             f"laterstep-session_{version}_amd64.deb"]
    if with_rdp:
        files.append(f"laterstep-rdp_{version}_amd64.deb")
    return files


def payload(folder, version, with_rdp=False):
    files = release_names(version, with_rdp)
    return b"".join(len(data).to_bytes(4, "big") + data for data in
                    ((folder / name).read_bytes() for name in files))


def receive(stream, folder, version, with_rdp=False):
    folder.mkdir(mode=0o700)
    for name in release_names(version, with_rdp):
        size = int.from_bytes(stream.read(4), "big")
        if not 0 < size <= (64 * 1024 * 1024 if name.endswith(".deb") else 16384):
            raise ValueError("Invalid length")
        data = stream.read(size)
        if len(data) != size:
            raise ValueError("Incomplete input")
        (folder / name).write_bytes(data)
    if stream.read(1):
        raise ValueError("Unexpected input")


def apply_signed(installed, version):
    # No user paths, command lines or package filenames cross the privilege boundary.
    os.chdir("/")
    os.environ.clear()
    os.environ.update(PATH="/usr/sbin:/usr/bin:/sbin:/bin", LC_ALL="C", DEBIAN_FRONTEND="noninteractive")
    updates["require_platform"]()
    require_core_only()
    if installed_version() != installed or not updates["newer"](version, installed):
        raise ValueError("Installed version changed")
    with tempfile.TemporaryDirectory(dir="/var/tmp") as temp:
        source, new = Path(temp)/"input", Path(temp)/"verified"
        receive(sys.stdin.buffer, source, version)
        if stage(source, new, run("dpkg", "--print-architecture")) != version:
            raise ValueError("Unexpected package")
        expose_package(new)
        apt = apt_plan(new / DEB, installed, version)
        subprocess.run([apt[0], "-y", *apt[1:]], check=True, stdin=subprocess.DEVNULL)


def confirm_migration(installed, version, confirmed):
    if updates["migration"](installed, version) and not confirmed:
        series = version.rsplit(".", 1)[0]
        raise ValueError(f"Review the {series} release notes and pass --confirm-migration / "
                         f"{series} 系の変更内容を確認し、--confirm-migration を指定してください")


def online(root, installed, arch, version, confirmed=False):
    updates["require_platform"](arch)
    confirm_migration(installed, version, confirmed)
    if not updates["newer"](version, installed) or updates["latest"]() != version:
        raise ValueError("Check the latest version again")
    with tempfile.TemporaryDirectory() as temp:
        old, new = Path(temp)/"old", Path(temp)/"new"
        updates["download"](installed, old)
        updates["download"](version, new)
        live(root, argparse.Namespace(old=old, new=new, check_only=False, requested=version, confirm_migration=confirmed),
             installed, arch)


def live(root, args, installed, arch):
    if installed.startswith(updates["RDP_SERIES"]):
        require_core_only()
    updates["require_platform"](arch)
    with tempfile.TemporaryDirectory(dir="/tmp") as temp:
        work = Path(temp)
        old, new = work / "old", work / "new"
        if stage(args.old, old, arch) != installed:
            raise ValueError("Installed version mismatch / 旧版が導入済みの版と異なります")
        version = stage(args.new, new, arch)
        requested = getattr(args, "requested", None)
        if requested and version != requested:
            raise ValueError("Release changed")
        if not updates["newer"](version, installed):
            raise ValueError("Expected a newer stable release / 新しい正式版を指定してください")
        if not args.check_only:
            confirm_migration(installed, version, args.confirm_migration)
        expose_package(new)
        apt = apt_plan(new / DEB, installed, version)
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
        if requested:
            result = subprocess.run(["/usr/bin/pkexec", "--disable-internal-agent",
                                     "/usr/bin/laterstep-update", "apply", installed, version],
                                    input=payload(args.new, version))
            if result.returncode == 126:
                sys.exit(126)
            result.check_returncode()
        else:
            subprocess.run(["/usr/bin/sudo", *apt], check=True)
        if installed_version() != version or run("dpkg", "-V", "laterstep-session"):
            raise ValueError("Check installation / 導入状態を確認してください")
        subprocess.run(["/usr/bin/laterstep-check"], check=True)
        try:
            updates["record"](installed, version, dest)
        except OSError:
            print("Cannot save history / 更新履歴を保存できません", file=sys.stderr)
        notify(version)



RDP = "laterstep-rdp"
CORE = "laterstep-session"
ABI = "laterstep-rdp-abi-1"


def addon_version():
    return updates["addon_version"]()


def require_core_only():
    if addon_version():
        raise ValueError("Use offline bundle update / 追加導入済みです。ログアウト後に bundle で更新してください")


def offline():
    for opts in (["-x", "laterstep"], ["-f", r"^/usr/bin/python3 -I /usr/libexec/laterstep/rdp/server\.py "]):
        if subprocess.run(["/usr/bin/pgrep", *opts], stdout=subprocess.DEVNULL).returncode != 1:
            raise ValueError("Stop sharing and log out of LaterStep / 共有と待受を停止してログアウトしてください")


def check_bundle_plan(plan, changes):
    # Compare the complete set, including confirmations. Reject implicit dependencies.
    expected = []
    for package, (old, new) in changes.items():
        if not new:
            expected.append(f"Remv {package} [{old}]")
        else:
            prefix = f" [{old}]" if old else ""
            expected += [f"Inst {package}{prefix} ({new} ", f"Conf {package} ({new} "]
    for line in plan.splitlines():
        if line.startswith(("Inst ", "Conf ", "Remv ", "Purg ")):
            prefix = next((x for x in expected if line.startswith(x)), None)
            if not prefix:
                raise ValueError("Unexpected APT action / 予定外の変更: " + line)
            expected.remove(prefix)
    if expected:
        raise ValueError("Incomplete APT plan / 変更計画が一致しません")


def bundle_plan(directory, current, had, version, want, rollback):
    if installed_version() != current or addon_version() != (current if had else None):
        raise ValueError("Installed versions changed or mixed")
    if (not current.startswith(updates["RDP_SERIES"])
            or not all(updates["VERSION"].fullmatch(v) for v in (current, version))
            or (current != version and not updates["newer"](version, current)
                and not updates["newer"](current, version))):
        raise ValueError("Unsupported transition")
    # Preserve the installed package set across the 0.4 / 0.5 boundary.
    if current.startswith("0.5.") != version.startswith("0.5.") and had != want:
        raise ValueError("Change the optional package separately")
    if rollback != updates["newer"](current, version):
        raise ValueError("Use --rollback only for downgrades / 旧版への復旧には --rollback が必要です")
    changes = {}
    args = ["/usr/bin/apt-get", "--no-install-recommends"]
    if rollback:
        args.append("--allow-downgrades")
    if not (had and not want):
        args.append("--no-remove")
    args.append("install")
    if current != version:
        changes[CORE] = (current, version)
        args.append(directory / DEB)
    if want and (not had or current != version):
        changes[RDP] = (current if had else None, version)
        args.append(directory / "laterstep-rdp.deb")
    elif had and not want:
        changes[RDP] = (current, None)
        args.append("laterstep-rdp-")
    if not changes:
        raise ValueError("No changes / 変更はありません")
    plan = run(args[0], "-s", *args[1:])
    check_bundle_plan(plan, changes)
    return args


@contextmanager
def package_lock():
    # The directory survives a dpkg replacement of the executable. The
    # compositor takes a shared lock before accepting any share or listener.
    fd = os.open("/usr/libexec/laterstep", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if subprocess.run(["/usr/bin/pgrep", "-f", r"^/usr/bin/python3 -I /usr/libexec/laterstep/rdp/server\.py "],
                          stdout=subprocess.DEVNULL).returncode != 1:
            raise ValueError("Stop the RDP helper first")
        yield
    finally:
        os.close(fd)


def managed_transition(current, version, had, want, rollback):
    if not all(updates["VERSION"].fullmatch(v) and v.startswith(updates["RDP_SERIES"]) for v in (current, version)):
        raise ValueError("Only stable 0.4 and 0.5 packages can be managed here")
    # Never silently add or discard the optional package on a version change.
    if current == version:
        if had == want or rollback:
            raise ValueError("Expected an optional package change")
    elif not (had and want) or rollback != updates["newer"](current, version):
        raise ValueError("Expected a paired upgrade or recovery")


def apply_bundle(current, version, had, want, rollback, managed=False):
    # Rebuild the plan from bounded, independently verified stdin in a root-only workspace.
    os.chdir("/")
    os.environ.clear()
    os.environ.update(PATH="/usr/sbin:/usr/bin:/sbin:/bin", LC_ALL="C", DEBIAN_FRONTEND="noninteractive")
    updates["require_platform"]()
    with tempfile.TemporaryDirectory(dir="/var/tmp") as temp:
        source, new = Path(temp)/"input", Path(temp)/"verified"
        receive(sys.stdin.buffer, source, version, want)
        if stage(source, new, "amd64", want) != version:
            raise ValueError("Version changed")
        expose_package(new)
        if want:
            (new / "laterstep-rdp.deb").chmod(0o644)
        apt = bundle_plan(new, current, had, version, want, rollback)
        if not managed:
            offline()
        subprocess.run([apt[0], "-y", *apt[1:]], check=True, stdin=subprocess.DEVNULL)


def bundle(root, args, installed, arch):
    updates["require_platform"](arch)
    managed = getattr(args, "managed", False)
    if not managed:
        offline()
    had, want = bool(addon_version()), args.with_rdp
    with tempfile.TemporaryDirectory() as temp:
        old, new = Path(temp)/"old", Path(temp)/"new"
        if stage(args.old, old, arch, had) != installed:
            raise ValueError("Wrong previous version")
        version = stage(args.new, new, arch, want)
        if managed:
            if version != args.version or had != args.had:
                raise ValueError("The selected package state changed")
            managed_transition(installed, version, had, want, args.rollback)
        if args.confirm and not managed:
            confirm_migration(installed, version, args.confirm_migration)
        bundle_plan(new, installed, had, version, want, args.rollback)
        print(f"{CORE} {installed} -> {version}, {RDP} {had} -> {want}", flush=True)
        if not args.confirm:
            print("Preview only / 確認のみ。変更には --confirm が必要です")
            return
        data = backup["snapshot"](root)
        dest = Path(tempfile.mkdtemp(prefix=f"LaterStep-rollback-before-{version}-tmp", dir=Path.home()))
        print("Backup / 退避先", dest, flush=True)
        for name in release_names(installed, had):
            shutil.copyfile(args.old / name, dest / name)
        if stage(dest, Path(temp)/"saved", arch, had) != installed:
            raise ValueError("Backup mismatch")
        shutil.copyfile(old / DEB, dest / DEB)
        shutil.copyfile(old / (DEB + ".sha256"), dest / (DEB + ".sha256"))
        backup["atomic_text"](dest / "settings.json", data)
        if inspect(dest, arch) != installed or backup["snapshot"](root) != data:
            raise ValueError("Settings or package changed")
        check_root(root)
        command = (["/usr/bin/pkexec", "--disable-internal-agent", "/usr/bin/laterstep-update", "apply-managed"]
                   if managed else ["/usr/bin/sudo", "/usr/bin/laterstep-update", "apply-bundle"])
        try:
            subprocess.run([*command, installed, version, str(int(had)), str(int(want)), str(int(args.rollback))],
                           input=payload(args.new, version, want), check=True)
        except subprocess.CalledProcessError as error:
            if managed and error.returncode == 126:
                sys.exit(126)
            raise
        if (installed_version() != version or addon_version() != (version if want else None)
                or run("dpkg", "-V", CORE, *([RDP] if want else []))):
            raise ValueError("Check package integrity")
        try:
            if installed == version:
                updates["record"](installed, version, dest, rdp_change="rdp-add" if want else "rdp-remove")
            else:
                updates["record"](installed, version, dest)
        except OSError:
            print("Cannot save history / 更新履歴を保存できません", file=sys.stderr)
        print("PASS bundle")


def manage(root, args, installed, arch):
    """Prepare as the user. Only package bytes and constrained flags reach pkexec."""
    updates["require_platform"](arch)
    if installed != args.current or addon_version() != (installed if args.had else None):
        raise ValueError("Installed packages changed")
    want = args.with_rdp
    rollback = updates["newer"](installed, args.version)
    managed_transition(installed, args.version, args.had, want, rollback)
    confirm_migration(installed, args.version, args.confirm_migration)
    if args.saved:
        if (updates["bundle_backup"](args.saved) != (args.version, want)
                or updates["newer"](args.version, installed)):
            raise ValueError("Unexpected backup")
    elif rollback or (installed != args.version and updates["latest"]() != args.version):
        raise ValueError("Check the latest version again")
    with package_lock():
        pass  # Fail before downloading. The privileged process locks again through APT.
    with tempfile.TemporaryDirectory() as temp:
        old, new = Path(temp)/"old", Path(temp)/"new"
        updates["download"](installed, old, args.had or (want and installed == args.version and not args.saved))
        if args.saved:
            new = args.saved
        elif installed == args.version:
            new = old
        else:
            updates["download"](args.version, new, want)
        bundle(root, argparse.Namespace(old=old, new=new, managed=True, confirm=True, with_rdp=want,
                                        had=args.had, version=args.version, rollback=rollback), installed, arch)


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
    commands.add_parser("check")
    commands.add_parser("login")
    online_parser = commands.add_parser("upgrade")
    online_parser.add_argument("version")
    privileged = commands.add_parser("apply", help="internal authenticated install")
    privileged.add_argument("installed")
    privileged.add_argument("version")
    pair = commands.add_parser("bundle", help="Offline signed desktop and RDP package plan")
    pair.add_argument("old", type=Path)
    pair.add_argument("new", type=Path)
    choice = pair.add_mutually_exclusive_group(required=True)
    choice.add_argument("--with-rdp", action="store_true")
    choice.add_argument("--without-rdp", action="store_true")
    pair.add_argument("--confirm", action="store_true")
    pair.add_argument("--rollback", action="store_true")
    managed = commands.add_parser("manage", help="Manage the local optional package")
    managed.add_argument("current")
    managed.add_argument("version")
    managed.add_argument("--had-rdp", dest="had", action="store_true")
    managed.add_argument("--with-rdp", action="store_true")
    managed.add_argument("--saved", type=Path)
    managed.add_argument("--confirm", required=True, action="store_true")
    for command in (upgrade, online_parser, pair, managed):
        command.add_argument("--confirm-migration", action="store_true",
                             help="Confirm the move to the next release series")
    for action in ("apply-bundle", "apply-managed"):
        admin = commands.add_parser(action, help="internal authenticated install")
        admin.add_argument("current")
        admin.add_argument("version")
        admin.add_argument("flags", nargs=3, choices=["0", "1"])
    args = parser.parse_args()
    if args.action in ("apply", "apply-bundle", "apply-managed"):
        if os.geteuid() != 0 or Path(__file__).resolve() != Path("/usr/bin/laterstep-update"):
            raise ValueError("Use the installed updater")
        if args.action == "apply-managed":
            flags = tuple(flag == "1" for flag in args.flags)
            managed_transition(args.current, args.version, *flags)
            with package_lock():
                return apply_bundle(args.current, args.version, *flags, managed=True)
        if args.action == "apply-bundle":
            if not updates["VERSION"].fullmatch(args.current):
                raise ValueError("Invalid current version")
            return apply_bundle(args.current, args.version, *(flag == "1" for flag in args.flags))
        with package_lock():
            return apply_signed(args.installed, args.version)
    if os.geteuid() == 0:
        raise ValueError("Run without sudo / 一般ユーザーで実行してください")
    if args.action in ("login", "check"):
        print(updates["check"](installed_version(), args.action == "login"))
        return
    if args.action in ("prepare", "restore") and subprocess.run(
            ["pgrep", "-u", str(os.getuid()), "-x", "laterstep"], stdout=subprocess.DEVNULL).returncode != 1:
        raise ValueError("Log out of LaterStep / LaterStep からログアウトしてください")
    root = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config") / "laterstep"
    check_root(root)
    version = installed_version()
    arch = run("dpkg", "--print-architecture")
    if args.action == "upgrade":
        online(root, version, arch, args.version, args.confirm_migration)
    elif args.action == "live":
        live(root, args, version, arch)
    elif args.action == "manage":
        manage(root, args, version, arch)
    elif args.action == "bundle":
        bundle(root, args, version, arch)
    elif args.action == "prepare":
        prepare(root, args.old, args.new, args.dest, version, arch)
    else:
        restore(root, args.dest, version, arch)


if __name__ == "__main__":
    try:
        main()
    except updates["UnsupportedUpdate"] as exc:
        print(exc, file=sys.stderr)
        sys.exit(65)
    except (ConnectionError, TimeoutError, http.client.HTTPException, urllib.error.URLError) as exc:
        print(exc, file=sys.stderr)
        sys.exit(69)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        sys.exit(f"Stopped / 中止: {exc}")
