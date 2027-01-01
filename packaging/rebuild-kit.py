"""Build an offline Cargo registry next to an extracted LaterStep source candidate."""
import csv
import hashlib
import json
import os
import platform
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib


def index_path(name):
    if len(name) <= 2:
        return Path(str(len(name)), name)
    if len(name) == 3:
        return Path("3", name[0], name)
    return Path(name[:2], name[2:4], name)


def inspect_source(src, tree, excluded):
    """Keep source file bytes unchanged. Use path overrides for reduced crates."""
    prefix = src.stem + "/"
    omit = {n for n in excluded if n.startswith(prefix)}
    files = 0
    with tarfile.open(src) as archive:
        for member in archive:
            path = Path(member.name)
            if (not member.isfile() or not member.name.startswith(prefix)
                    or ".." in path.parts or path.as_posix() != member.name):
                sys.exit(f"Unexpected archive member: {member.name}")
            files += 1
            if member.name in omit:
                excluded.remove(member.name)
                continue
            data = archive.extractfile(member).read()
            if b"\0" in data:
                sys.exit(f"Review binary file: {member.name}")
            if omit:
                dest = tree / "reduced" / path
                dest.parent.mkdir(exist_ok=True, parents=True)
                with dest.open("xb") as out:
                    out.write(data)
                if member.mode & 0o111:
                    dest.chmod(0o755)
    if omit and src.stem.startswith("khronos_api-"):
        # build.rs enumerates this directory even for EGL-only builds.
        (tree / "reduced" / src.stem / "api_webgl/extensions").mkdir(parents=True)
    return files, len(omit)


def prepare(directory):
    root = Path(__file__).resolve().parents[1]
    home = Path(os.getenv("CARGO_HOME", Path.home() / ".cargo"))
    registry = home / "registry"
    cache, = (registry / "cache").glob("index.crates.io-*")
    index = registry / "index" / cache.name / ".cache"
    with (root / "docs/cargo-audit.tsv").open() as f:
        audit = {(r["name"], r["version"]): r for r in csv.DictReader(f, delimiter="\t")}
    packages = tomllib.loads((root / "Cargo.lock").read_text())["package"]
    locked = {(p["name"], p["version"]): p["checksum"] for p in packages if "source" in p}
    if locked != {key: r["sha256"] for key, r in audit.items()}:
        sys.exit("Cargo.lock and audited package checksums differ")
    directory.mkdir()
    (directory / "original-source.txt").write_text(cache.name + "\n")
    tree = directory.parent
    excluded = set((tree / "packaging/rebuild-exclude.txt").read_text().splitlines())
    lock = (tree / "Cargo.lock").read_text()
    shutil.copyfile(tree / "Cargo.lock", tree / "Cargo.lock.upstream")
    overrides = []
    summary = ["name\tversion\tlicense\tfiles\tomitted\tupstream_sha256"]
    count = 0
    for (name, version), checksum in sorted(locked.items()):
        # Cargo resolves all targets, but only needs the selected native archives.
        relative = index_path(name)
        fields = (index / relative).read_bytes().split(b"\0")
        record = fields[fields.index(version.encode()) + 1]
        data = json.loads(record)
        if (data["name"], data["vers"], data["cksum"]) != (name, version, checksum):
            sys.exit(f"Invalid index entry for {name} {version}")
        dest = directory / "index" / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("ab") as f:
            f.write(record + b"\n")
        row = audit[name, version]
        if row["scope"] == "other":
            continue
        if row["scope"] != "kms" or row["root_or_supplement"] == "REVIEW":
            sys.exit(f"Unreviewed dependency: {name} {version}")
        src = cache / f"{name}-{version}.crate"
        if hashlib.sha256(src.read_bytes()).hexdigest() != checksum:
            sys.exit(f"Archive mismatch: {src.name}")
        files, omitted = inspect_source(src, tree, excluded)
        summary.append(f"{name}\t{version}\t{row['license']}\t{files}\t{omitted}\t{checksum}")
        if omitted:
            header = f'name = "{name}"\nversion = "{version}"\n'
            before = header + 'source = "registry+https://github.com/rust-lang/crates.io-index"\n' + f'checksum = "{checksum}"\n'
            if lock.count(before) != 1:
                sys.exit(f"Unexpected lock entry: {name}")
            lock = lock.replace(before, header)
            overrides.append(f'{name} = {{ path = "reduced/{src.stem}" }}')
        else:
            shutil.copyfile(src, directory / src.name)
        count += 1
    if excluded:
        sys.exit(f"Unmatched exclusion: {sorted(excluded)}")
    (tree / "Cargo.lock").write_text(lock)
    inventory = "\n".join(summary) + "\n"
    if inventory != (tree / "docs/rebuild-audit.tsv").read_text():
        sys.exit("Recheck dependency sources and update the reviewed inventory")
    print(f"Locked registry entries: {len(locked)}, KMS sources: {count}, reduced: {len(overrides)}")
    return "\n".join(overrides)


def pack(destination):
    root = Path(__file__).resolve().parents[1]
    paths = ["build.rs", "preview", "Cargo.toml", "Cargo.lock", "LICENSE", "src", "tests", "portal", "scripts",
             "third_party", "packaging", "help", "docs", "examples", "README.md", "README.en.md"]
    subprocess.run(["git", "diff", "--exit-code", "--quiet", "--", *paths], cwd=root, check=True)
    if subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", "--", *paths], cwd=root):
        sys.exit("Unexpected untracked files in the source candidate")
    names = subprocess.check_output(["git", "ls-files", "-z", "--", *paths], cwd=root)
    if b"scripts/edit-plasma.py\0" not in names or b"docs/rebuild.md\0" not in names:
        sys.exit("Run inside the reviewed Git source candidate, including the rebuild instructions")
    with tempfile.TemporaryDirectory() as tmp:
        tree = Path(tmp) / "LaterStep"
        for name in names.decode().split("\0")[:-1]:
            src = root / name
            if src.is_symlink() or not src.is_file():
                sys.exit(f"Unexpected file: {name}")
            (tree / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(src, tree / name)
        overrides = prepare(tree / "registry")
        (tree / ".cargo").mkdir()
        (tree / ".cargo/config.toml").write_text(
            '[source.crates-io]\nreplace-with = "offline"\n'
            '[source.offline]\nlocal-registry = "registry"\n[net]\noffline = true\n'
            '[patch.crates-io]\n' + overrides + "\n")
        versions = [subprocess.check_output(command, text=True) for command in
                    (["rustc", "-vV"], ["cargo", "-V"], ["dpkg", "--print-architecture"])]
        if platform.freedesktop_os_release().get("ID") == "debian":
            versions.append(subprocess.check_output(
                ["dpkg-query", "-W", "base-files", "cargo", "rustc", "gcc", "binutils",
                 "libc6-dev", "libglib2.0-dev", "libseat-dev"], text=True))
            # x11-dl 2.21.0 embeds optional pkg-config results in generated Rust.
            # Record availability without publishing local build paths.
            modules = ("xext gl xcursor xxf86vm xft xinerama xi x11 x11-xcb xmu "
                       "xrandr xtst xrender xpresent xscrnsaver xt")
            for module in modules.split():
                probe = subprocess.run(["pkg-config", "--variable=libdir", module],
                                       capture_output=True, text=True)
                if probe.returncode == 0:
                    value = ("standard" if probe.stdout.strip() == "/usr/lib/x86_64-linux-gnu"
                             else "other")
                elif probe.returncode == 1:
                    value = "unavailable"
                else:
                    probe.check_returncode()
                versions.append(f"x11-dl {module} {value}\n")
        (tree / "BUILD-TOOLS.txt").write_text("".join(versions))

        def normalize(info):
            info.uid = info.gid = info.mtime = 0
            info.uname = info.gname = ""
            info.mode = 0o755 if info.isdir() or info.mode & 0o111 else 0o644
            info.pax_headers = {}
            return info

        with tarfile.open(destination, "x:xz", preset=2) as tar:
            tar.add(tree, arcname="LaterStep", filter=normalize)


if __name__ == "__main__":
    pack(Path(sys.argv[1]))
