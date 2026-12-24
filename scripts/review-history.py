"""Report counts only, never matching contents. Local reachable Git objects only."""
import collections
import re
import subprocess

def git(*args):
    return subprocess.check_output(["git", *args])

patterns = {
    "home": rb"/(?:home|Users)/[\w.-]+/",
    "private-ip": rb"(?<![\d.])(?:192\.168|172\.(?:1[6-9]|2\d|3[01])|10\.\d{1,3})\.\d{1,3}\.\d{1,3}\b",
    "mail": rb"[\w.+-]+@[\w-]+(?:\.[\w-]+)+\b",
    "key": rb"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----",
    "token": rb"\b(?:gh[pousr]_[\w]{30,}|github_pat_[\w]{40,}|AKIA[A-Z0-9]{16}|sk-[a-zA-Z0-9_-]{30,})",
    "credential-url": rb"://[^\s/:]+:[^\s/@]+@",
    "assignment": rb'''(?i)\b(?:password|passwd|secret|token|api[_-]?key)\s*[:=]\s*["']?[^\s"'$]{8,}''',
    "sensitive-path": rb"(?m)(?:^|/)(?:\.env(?:\.\w+)?|\.aws/|\.ssh/|id_rsa$|[^/\n]+\.(?:p12|pfx|key|pem)$)",
}
rules = {key: re.compile(value) for key, value in patterns.items()}
stats = collections.defaultdict(collections.Counter)

def inspect(group, data):
    stats[group]["objects"] += 1
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        stats[group]["png"] += 1
        if any(chunk in data for chunk in (b"eXIf", b"tEXt", b"iTXt", b"zTXt")):
            stats[group]["png-metadata"] += 1
        return
    for key, regex in rules.items():
        if (key != "sensitive-path" or group == "path-occurrences") and regex.search(data):
            stats[group][key] += 1

objects = git("rev-list", "--objects", "--all", "--no-object-names").splitlines()
current = set(git("ls-tree", "-r", "--format=%(objectname)", "HEAD").splitlines())
with subprocess.Popen(["git", "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as cat:
    for oid in objects:
        cat.stdin.write(oid + b"\n")
        cat.stdin.flush()
        _, kind, size = cat.stdout.readline().split()
        data = cat.stdout.read(int(size))
        if cat.stdout.read(1) != b"\n":
            raise SystemExit("Incomplete Git object")
        if kind == b"blob":
            inspect("head" if oid in current else "past-only", data)
        elif kind in (b"commit", b"tag"):
            header, _, message = data.partition(b"\n\n")
            inspect("identity", header)
            inspect("message", message)
    cat.stdin.close()
    if cat.wait():
        raise SystemExit("git cat-file failed")
for path in git("log", "--all", "--format=", "--name-only", "-z", "--no-renames").split(b"\0"):
    if path:
        inspect("path-occurrences", path)
for group, counts in sorted(stats.items()):
    print(group, dict(counts))
