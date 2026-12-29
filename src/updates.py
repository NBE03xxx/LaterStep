"""One-shot release lookup. No credentials, telemetry or periodic polling."""
import datetime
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
VERSION = re.compile(r"0\.2\.(0|[1-9][0-9]{0,8})")
CONFIG = Path(os.getenv("XDG_CONFIG_HOME") or Path.home() / ".config") / "laterstep"
STATE = Path(os.getenv("XDG_STATE_HOME") or Path.home() / ".local/state") / "laterstep" / "updates"
OFF = CONFIG / "disable-update-check"


def newer(candidate, installed):
    return bool(VERSION.fullmatch(candidate) and VERSION.fullmatch(installed)
                and int(candidate.split(".")[-1]) > int(installed.split(".")[-1]))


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


def record(old, version, dest):
    entries = read_state("history").get("entries")
    entries = entries if isinstance(entries, list) else []
    save_state("history", {"entries": [[timestamp(), old, version, str(dest)]] + entries[:19]})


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
        raise ValueError("Unsupported release")
    return tag[1:]


def check(installed, login=False):
    if login and OFF.exists():
        return ""
    STATE.mkdir(parents=True, exist_ok=True, mode=0o700)
    with (STATE / "check.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        version = latest()
        cache = read_state("latest")
        cache.update(version=version, checked=timestamp())
        show = (login and not OFF.exists() and newer(version, installed)
                and cache.get("notified") != version)
        if show:
            cache["notified"] = version
        save_state("latest", cache)
        return version if show or not login else ""


def download(version, folder):
    if not VERSION.fullmatch(version):
        raise ValueError("Expected a stable release")
    folder.mkdir(mode=0o700)
    url = RELEASES + "download/v" + version + "/"
    for name in ("SHA256SUMS", "SHA256SUMS.sig", "laterstep-release.pub",
                 f"laterstep-session_{version}_amd64.deb"):
        data = fetch(url + name, 64 * 1024 * 1024 if name.endswith(".deb") else 16384)
        (folder / name).write_bytes(data)
