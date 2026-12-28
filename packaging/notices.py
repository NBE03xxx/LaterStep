"""Offline KMS notices and a separate all-target Cargo.lock audit."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tomllib
from xml.etree import ElementTree

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--require-reviewed", action="store_true",
                    help="return a failure if any selected dependency lacks license evidence")
parser.add_argument("--audit", action="store_true", help="list all locked targets as TSV")
args = parser.parse_args()
host = next(line.split()[1] for line in subprocess.check_output(
    ["rustc", "-vV"], text=True).splitlines() if line.startswith("host:"))


def dependencies(*options):
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--features", "kms", *options]))
    return {(p["name"], p["version"]): p for p in data["packages"]
            if p["id"] != data["resolve"]["root"]}


native = dependencies("--filter-platform", host)
packages = dependencies() if args.audit else native
extra = Path("third_party/cargo")
sources = {}
for line in (extra / "sources.txt").read_text().splitlines():
    name, version, filename, url = line.split()
    sources[name, version] = (filename, url)
texts = {}
missing = []
if args.audit:
    locked = {(p["name"], p["version"]): p["checksum"]
              for p in tomllib.loads(Path("Cargo.lock").read_text())["package"] if "source" in p}
    if packages.keys() != locked.keys():
        sys.exit("Cargo.lock and metadata differ")
    print("name", "version", "scope", "license", "root_or_supplement", "sha256", sep="\t")
else:
    print("Native KMS build dependency inventory (includes build-time tools)")
    print("Review entries marked REVIEW before publication.")
    print("Additional notices include bundled subcomponents and protocol XML credits.")
    print("MPL-2.0: option-ext source is included below with its original manifest.\n")

# These fixed source files carry additional notices outside LICENSE files.
# Check the identifying line instead of silently truncating an updated notice.
headers = {
    ("cursor-icon", "src/lib.rs"): (34, 101, "END OF W3C SHORT NOTICE"),
    ("winit", "src/keyboard.rs"): (3, 70, "END OF W3C SHORT NOTICE"),
    ("futures-channel", "src/mpsc/queue.rs"): (1, 26, "*/"),
    ("xkbcommon", "src/xkb/keysyms.rs"): (1, 47, "*/"),
    ("xkeysym", "src/lib.rs"): (1203, 1227, "*/"),
}

for key, package in sorted(packages.items()):
    name, version = key
    label = f"{name} {version}"
    directory = Path(package["manifest_path"]).parent
    files = {f.name: f for f in directory.iterdir() if f.is_file() and not f.is_symlink()
             and f.name.lower().startswith(("license", "licence", "copying", "notice", "copyright"))}
    if not files and key in sources:
        filename, url = sources[key]
        revision = json.loads((directory / ".cargo_vcs_info.json").read_text())["git"]["sha1"]
        if revision not in url.split("/"):
            sys.exit(f"Source revision mismatch: {label}")
        if not args.audit:
            print(url)
        if filename != "REVIEW":
            supplement = extra / filename
            if supplement.is_symlink() or not supplement.is_file() or not supplement.read_text().strip():
                sys.exit(f"Missing supplement: {label}")
            files[str(extra / filename)] = extra / filename
    if not files or not package["license"] or not any(f.read_bytes().strip() for f in files.values()):
        missing.append(label)
    license_id = package["license"] or "unknown"
    if args.audit:
        archive = directory.parents[2] / "cache" / directory.parent.name / (directory.name + ".crate")
        if hashlib.sha256(archive.read_bytes()).hexdigest() != locked[key]:
            sys.exit(f"Archive checksum mismatch: {label}")
        print(name, version, "kms" if key in native else "other", license_id,
              "REVIEW" if label in missing else ";".join(sorted(files)), locked[key], sep="\t")
        continue
    print(label, license_id + (" REVIEW" if label in missing else ""))
    if key == ("drm-fourcc", "2.2.0"):
        print("Supplement only: later upstream LICENSE, not present at the pinned revision")
        print("https://github.com/danielzfranklin/drm-fourcc-rs/blob/bb1b81f184650e1418e1dce512e34071675206d7/LICENSE")
        files["later upstream LICENSE (supplement only)"] = extra / "drm-fourcc-later.txt"
    if name == "khronos_api":
        files["api_angle / upstream LICENSE"] = Path("third_party/ANGLE-BSD.txt")
    for (crate, path), (start, end, marker) in headers.items():
        if crate != name:
            continue
        lines = (directory / path).read_text().splitlines()[start - 1:end]
        if not lines or marker not in lines[-1] or not any("Copyright" in line for line in lines):
            sys.exit(f"Review embedded notice: {name}/{path}")
        texts.setdefault("\n".join(lines), []).append(f"{label} / {path}")
    # Nested notices supplement the crate license, never replace it.
    for f in directory.rglob("*"):
        if f.is_symlink() or not f.is_file():
            continue
        path = f.relative_to(directory).as_posix()
        if (f.parent.name == "LICENSES" or f.name.startswith(("LICENSE", "COPYING", "NOTICE"))
                or (name == "option-ext" and (path == "Cargo.toml.orig" or path.startswith("src/")))):
            files[path] = f
        if name in ("input-sys", "gbm-sys") and path.startswith("include/") and path.endswith(".h"):
            header, sep, _ = f.read_text().partition("*/")
            if not sep or "Permission is hereby granted" not in header:
                sys.exit(f"Review embedded notice: {name}/{path}")
            texts.setdefault(header + sep, []).append(f"{label} / {path}")
        if name.startswith("wayland-") and f.suffix == ".xml":
            credit = ElementTree.parse(f).findtext("copyright")
            if credit:
                texts.setdefault(credit.strip(), []).append(f"{label} / {path}")
        if name == "khronos_api" and f.suffix == ".xml":
            parser_xml = ElementTree.XMLParser(target=ElementTree.TreeBuilder(insert_comments=True))
            root = ElementTree.parse(f, parser=parser_xml).getroot()
            for node in root:
                if node.tag in (ElementTree.Comment, "comment") and "Copyright" in (node.text or ""):
                    texts.setdefault(node.text.strip(), []).append(f"{label} / {path}")
    for path, file in sorted(files.items()):
        texts.setdefault(file.read_text(encoding="utf-8"), []).append(f"{label} / {path}")
for content, labels in sorted(texts.items(), key=lambda item: sorted(item[1])):
    print("\n---\n" + "\n".join(sorted(labels)) + "\n\n" + content)
print(f"Dependencies: {len(packages)}, review: {len(missing)}", file=sys.stderr)

if args.require_reviewed and missing:
    sys.exit("Missing license evidence: " + ", ".join(missing))
