"""Create a local, uncommitted source candidate without remotes or source history."""
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile


root = Path(__file__).resolve().parents[1]


def git(*args, cwd=root):
    return subprocess.check_output(["git", *args], cwd=cwd)


if git("status", "--porcelain", "--untracked-files=normal"):
    raise SystemExit("Commit or set aside local changes before preparing a source candidate.")
target = root / "target"
target.mkdir(exist_ok=True)
base = Path(tempfile.mkdtemp(prefix="source-candidate-", dir=target))
tree = git("rev-parse", "HEAD^{tree}").decode().strip()
archive = base / "LaterStep.tar.gz"
# A tree (not a commit) leaves the internal commit ID out of the tar header.
git("archive", "--format=tar.gz", "--prefix=LaterStep/", "-o", str(archive), tree)
excluded = {"AGENTS.md", "HEADERBAR.md", "LAUNCHER.md", "MENUSYSTEM.md",
            ".git", ".env", "target", ".codex", ".ssh", ".aws"}
required = {"README.md", "README.en.md", "CHANGELOG.md", "CONTRIBUTING.md",
            "SECURITY.md", "LICENSE", "third_party/Smithay-MIT.txt", "Cargo.lock",
            "help/ja.md", "help/en.md", "help/index.html", "help/search.js", "help/style.css",
            "scripts/build-help.py", "packaging/laterstep-help", "packaging/org.laterstep.Help.desktop",
            "Cargo.toml", "src/main.rs", ".github/workflows/check.yml"}
files = set()
with tarfile.open(archive) as tar:
    for member in tar:
        path = Path(member.name)
        if (path.parts[:1] != ("LaterStep",) or ".." in path.parts
                or excluded.intersection(path.parts)
                or not (member.isfile() or member.isdir())
                or path.suffix in {".deb", ".pem", ".key", ".p12", ".pfx"}):
            raise SystemExit(f"Unexpected archive entry: {path}")
        if member.isfile():
            files.add(str(path.relative_to("LaterStep")))
    if not required <= files:
        raise SystemExit(f"Missing files: {sorted(required - files)}")
    tar.extractall(base, filter="data")

repo = base / "LaterStep"
git("init", "--quiet", "--initial-branch=main", "--template=", cwd=repo)
git("add", "--force", "--all", cwd=repo)
staged = set(git("ls-files", "-z", cwd=repo).decode().split("\0")) - {""}
if staged != files or git("remote", cwd=repo) or git("for-each-ref", cwd=repo):
    raise SystemExit("Candidate repository inventory or isolation check failed.")
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
(base / "SHA256SUMS").write_text(f"{digest}  {archive.name}\n")
print(f"{len(files)} staged files, no commits or remotes")
print(base)
