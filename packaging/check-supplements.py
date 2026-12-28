"""Reproduce the five KMS license supplements from signed distribution indices.

Usage: python3 packaging/check-supplements.py UBUNTU_DIR DEBIAN_DIR
Each directory holds InRelease, Sources.xz, archive-keyring.gpg and the
corresponding Debian packaging archives. Use independently trusted keyrings.
"""
import hashlib
import lzma
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tomllib

root = Path(__file__).resolve().parents[1]
locked = {pkg["name"]: pkg for pkg in tomllib.loads((root / "Cargo.lock").read_text())["package"]}


def verify(folder, component, base, names):
    subprocess.run(["gpgv", "--keyring", str(folder.resolve() / "archive-keyring.gpg"),
                    str(folder / "InRelease")], check=True)
    index = folder / "Sources.xz"
    digest = hashlib.sha256(index.read_bytes()).hexdigest()
    entry = f"{digest} {index.stat().st_size} {component}/source/Sources.xz"
    lines = (folder / "InRelease").read_text().splitlines()
    if not any(" ".join(line.split()) == entry for line in lines):
        sys.exit("Sources.xz checksum mismatch")
    found = set()
    with lzma.open(index, "rt") as stream:
        record = []
        for line in stream:
            if line.strip():
                record.append(line)
                continue
            if not record:
                continue
            name = record[0].strip().removeprefix("Package: rust-")
            text = "".join(record)
            record = []
            if name not in names:
                continue
            pkg = locked[name]
            orig = f"rust-{name}_{pkg['version']}.orig.tar.gz"
            hashes = {f: h for h, f in re.findall(r"^ ([a-f0-9]{64}) +\d+ (\S+)$", text, re.M)}
            if hashes.get(orig) != pkg["checksum"]:
                continue
            archive, = [f for f in hashes if f.endswith(".debian.tar.xz")]
            if Path(archive).name != archive:
                sys.exit("Unexpected archive path")
            path = folder / archive
            if hashlib.sha256(path.read_bytes()).hexdigest() != hashes[archive]:
                sys.exit(f"Checksum mismatch: {archive}")
            directory = re.search(r"^Directory: (\S+)$", text, re.M)[1]
            with tarfile.open(path, "r:xz") as tar:
                notice = tar.extractfile("debian/copyright").read()
            header = (f"Source: {base}/{directory}/{archive}\nSHA256: {hashes[archive]}\n"
                      f"Original crate SHA256: {pkg['checksum']}\nFile: debian/copyright\n\n")
            if (root / "third_party/cargo" / f"{name}.txt").read_bytes() != header.encode() + notice:
                sys.exit(f"Notice mismatch: {name}")
            found.add(name)
    if found != names:
        sys.exit(f"Missing matches: {sorted(names - found)}")
    print("Verified", *sorted(found))


if __name__ == "__main__":
    ubuntu, debian = map(Path, sys.argv[1:])
    verify(ubuntu, "universe", "https://archive.ubuntu.com/ubuntu",
           {"drm-fourcc", "pixman", "pixman-sys"})
    verify(debian, "main", "https://deb.debian.org/debian", {"libseat", "libseat-sys"})
