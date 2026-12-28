"""Prepare an editable local Plasma crate in a fresh copy of the rebuild kit."""
import hashlib
from pathlib import Path
import tarfile
import tomllib


def main():
    root = Path(__file__).resolve().parents[1]
    manifest = root / "Cargo.toml"
    lock = root / "Cargo.lock"
    name = "wayland-protocols-plasma"
    original = lock.read_text()
    pkg, = [p for p in tomllib.loads(original)["package"] if p["name"] == name]
    if (root / "plasma").exists() or "checksum" not in pkg or "[patch." in manifest.read_text():
        raise SystemExit("Use a fresh copy of the rebuild kit")
    crate = f"{name}-{pkg['version']}"
    archive = root / "registry" / (crate + ".crate")
    if hashlib.sha256(archive.read_bytes()).hexdigest() != pkg["checksum"]:
        raise SystemExit("Crate checksum mismatch")
    src = root / "plasma"
    src.mkdir()
    with tarfile.open(archive) as tar:
        for item in tar:
            path = Path(item.name)
            if path.parts[0] != crate or ".." in path.parts or not (item.isfile() or item.isdir()):
                raise SystemExit("Unexpected archive entry")
            tar.extract(item, src, filter="data")
    # A path package has no registry URL or registry checksum. Preserve every
    # other resolution, including versions for platforms not built here.
    header = f'name = "{name}"\nversion = "{pkg["version"]}"\n'
    before = header + f'source = "{pkg["source"]}"\nchecksum = "{pkg["checksum"]}"\n'
    if original.count(before) != 1:
        raise SystemExit("Unexpected Cargo.lock format")
    with manifest.open("a") as stream:
        stream.write(f'\n[patch.crates-io]\n{name} = {{ path = "plasma/{crate}" }}\n')
    lock.write_text(original.replace(before, header))
    print(src / crate / "plasma-wayland-protocols/src/protocols/blur.xml")


if __name__ == "__main__":
    main()
