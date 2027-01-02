"""One-shot release lookup. No credentials, telemetry or periodic polling."""
import datetime
from contextlib import contextmanager
import stat
import platform
import subprocess
import fcntl
import http.client
import json
import os
from pathlib import Path
import re
import tempfile
import urllib.request
import urllib.parse

PROJECT = "NBE03xxx/LaterStep"
API = "https://api.github.com/repos/" + PROJECT + "/releases/latest"
RELEASES = "https://github.com/" + PROJECT + "/releases/"
VERSION = re.compile(r"0\.[2345]\.(?:0|[1-9][0-9]{0,8})")
RDP_SERIES = ("0.4.", "0.5.")
CONFIG = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config") / "laterstep"
STATE = Path(os.getenv("XDG_STATE_HOME") or Path.home() / ".local/state") / "laterstep" / "updates"
OFF = CONFIG / "disable-update-check"


def newer(candidate, installed):
    if not VERSION.fullmatch(candidate) or not VERSION.fullmatch(installed):
        return False
    target = tuple(map(int, candidate.split(".")))
    current = tuple(map(int, installed.split(".")))
    return current < target and target[1] <= current[1] + 1


class UnsupportedUpdate(ValueError):
    pass


def require_platform(arch=None):
    try:
        os_info = platform.freedesktop_os_release()
        if arch is None:
            arch = subprocess.check_output(
                ["/usr/bin/dpkg", "--print-architecture"], text=True, timeout=3).strip()
    except (OSError, subprocess.SubprocessError) as exc:
        raise UnsupportedUpdate("Cannot determine system") from exc
    if (os_info.get("ID"), os_info.get("VERSION_ID"), arch) != ("ubuntu", "26.04", "amd64"):
        raise UnsupportedUpdate("Requires Ubuntu 26.04 amd64 / Ubuntu 26.04 amd64 が必要です")


def migration(installed, version):
    return newer(version, installed) and installed.rsplit(".", 1)[0] != version.rsplit(".", 1)[0]


def timestamp():
    return datetime.datetime.now().astimezone().isoformat(timespec="minutes")


def read_state(name):
    try:
        value = json.loads((STATE / name).read_text())
        if isinstance(value, dict):
            return value
    except (OSError, ValueError):
        pass
    return {}


def save_state(name, data):
    STATE.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.NamedTemporaryFile(dir=STATE, mode="w", delete=False) as f:
        try:
            json.dump(data, f)
            f.flush()
            os.replace(f.name, STATE / name)
        finally:
            Path(f.name).unlink(missing_ok=True)


@contextmanager
def history_lock():
    STATE.mkdir(parents=True, exist_ok=True, mode=0o700)
    with (STATE / "history.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def history_entries():
    entries = read_state("history").get("entries")
    return entries if isinstance(entries, list) else []


def record(old, version, dest, *, rdp_change=None):
    row = [timestamp(), old, version, str(dest)]
    if rdp_change is not None:
        if rdp_change not in ("rdp-add", "rdp-remove") or old != version:
            raise ValueError("Invalid package history")
        row.append(rdp_change)
    with history_lock():
        rows = [row] + history_entries()[:19]
        save_state("history", {"entries": rows})


def forget_updates(expected, index):
    # History strings are display data only. Never follow a path from this file.
    with history_lock():
        rows = history_entries()
        if rows != expected:
            raise ValueError("History changed")
        if index is None:
            rows.clear()
        else:
            del rows[index]
        save_state("history", {"entries": rows})


ROLLBACK_NAME = re.compile(r"LaterStep-rollback-before-" + VERSION.pattern + r"(?:-tmp[a-z0-9_]{8})?")
ROLLBACK_FILES = ("laterstep-session.deb", "laterstep-session.deb.sha256", "settings.json")


def rollback_identity(path):
    # Only the updater's own private directories directly under HOME qualify.
    if path.parent != Path.home() or not ROLLBACK_NAME.fullmatch(path.name):
        return None
    try:
        folder = path.lstat()
        if (not stat.S_ISDIR(folder.st_mode) or folder.st_uid != os.getuid()
                or folder.st_mode & 0o077):
            return None
        names = {p.name for p in path.iterdir()}
        allowed = set(ROLLBACK_FILES)
        if names != allowed:
            cores = [n for n in names if re.fullmatch(r"laterstep-session_0\.[45]\.(?:0|[1-9][0-9]{0,8})_amd64\.deb", n)]
            if len(cores) != 1:
                return None
            allowed.update(["SHA256SUMS", "SHA256SUMS.sig", "laterstep-release.pub", cores[0]])
            addon = cores[0].replace("session", "rdp")
            if addon in names:
                allowed.add(addon)
        if names != allowed:
            return None
        files = [(path / name).lstat() for name in sorted(allowed)]
        if any(not stat.S_ISREG(f.st_mode) or f.st_uid != os.getuid() for f in files):
            return None
        return tuple((f.st_dev, f.st_ino, f.st_ctime_ns, f.st_size) for f in [folder, *files])
    except OSError:
        return None


def rollback_folders():
    # Include backups older than the 20 retained history entries.
    rows = {}
    for path in Path.home().glob("LaterStep-rollback-before-*"):
        identity = rollback_identity(path)
        if identity:
            rows[path] = identity
    return dict(sorted(rows.items(), key=lambda entry: entry[1][0][2], reverse=True))


def trash_rollback(path, expected):
    if not expected or rollback_identity(path) != expected:
        raise ValueError("Backup changed")
    from gi.repository import Gio
    if not Gio.File.new_for_path(str(path)).trash(None):
        raise OSError("Trash unavailable")


class SecureRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, url):
        target = urllib.parse.urlsplit(url)
        if target.scheme != "https" or target.hostname not in {
                "api.github.com", "github.com", "release-assets.githubusercontent.com",
                "objects.githubusercontent.com"}:
            raise ValueError("Unexpected redirect")
        return super().redirect_request(req, fp, code, msg, headers, url)


def fetch(url, limit):
    opener = urllib.request.build_opener(SecureRedirect())
    with opener.open(url, timeout=12) as response:
        data = response.read(limit + 1)
    if not data or len(data) > limit:
        raise ValueError("Unexpected release file size")
    return data


def latest():
    release = json.loads(fetch(API, 1024 * 1024))
    if (not isinstance(release, dict) or release.get("draft") is not False
            or release.get("prerelease") is not False):
        raise ValueError("Not a stable release")
    tag = release.get("tag_name")
    if not isinstance(tag, str) or not tag.startswith("v") or not VERSION.fullmatch(tag[1:]):
        raise UnsupportedUpdate("Unsupported release")
    return tag[1:]


def check(installed, login=False):
    if login and OFF.exists():
        return ""
    STATE.mkdir(parents=True, exist_ok=True, mode=0o700)
    require_platform()
    if not VERSION.fullmatch(installed):
        raise UnsupportedUpdate("Expected a stable 0.2.x, 0.3.x, 0.4.x or 0.5.x package")
    with (STATE / "check.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        version = latest()
        if installed.startswith("0.2.") and version.startswith("0.4."):
            raise UnsupportedUpdate("Install 0.3.4 first / 先に 0.3.4 に更新してください")
        if installed.startswith(("0.2.", "0.3.")) and version.startswith("0.5."):
            raise UnsupportedUpdate("Upgrade through 0.4.7 / 0.4.7 を経由してください")
        cache = read_state("latest")
        cache.update(version=version, checked=timestamp())
        show = (login and not OFF.exists() and newer(version, installed)
                and cache.get("notified") != version)
        if show:
            cache["notified"] = version
        save_state("latest", cache)
        return version if show or not login else ""


def addon_version():
    p = subprocess.run(["/usr/bin/dpkg-query", "-W", "-f=${db:Status-Status} ${Version}", "laterstep-rdp"],
                       capture_output=True, text=True, timeout=5, env={"LC_ALL": "C"})
    if p.returncode == 1 and "no packages found matching" in p.stderr:
        return None
    p.check_returncode()
    return package_version(p.stdout)


def package_version(status):
    """An interrupted installation must never look like an absent package."""
    state, _, version = status.strip().partition(" ")
    if state in ("not-installed", "config-files"):
        return None
    if state != "installed" or not version:
        raise ValueError("Incomplete installation. Run dpkg --audit and check the backup / "
                         "導入が完了していません。dpkg --audit の結果と退避先を確認してください")
    return version


def bundle_backup(folder):
    """Only infer the proposed action here. stage() authenticates the packages."""
    if not rollback_identity(folder):
        raise ValueError("Backup changed")
    cores = list(folder.glob("laterstep-session_0.[45].*_amd64.deb"))
    if len(cores) != 1:
        raise ValueError("Signed backup required")
    version = cores[0].name.split("_")[1]
    return version, (folder / f"laterstep-rdp_{version}_amd64.deb").is_file()


def download(version, folder, with_rdp=False):
    if not VERSION.fullmatch(version):
        raise ValueError("Expected a stable release")
    folder.mkdir(mode=0o700)
    url = RELEASES + "download/v" + version + "/"
    names = ["SHA256SUMS", "SHA256SUMS.sig", "laterstep-release.pub",
             f"laterstep-session_{version}_amd64.deb"]
    if with_rdp:
        if not version.startswith(RDP_SERIES):
            raise ValueError("Unsupported RDP release")
        names.append(f"laterstep-rdp_{version}_amd64.deb")
    for name in names:
        data = fetch(url + name, 64 * 1024 * 1024 if name.endswith(".deb") else 16384)
        (folder / name).write_bytes(data)
