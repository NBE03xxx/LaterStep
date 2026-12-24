#!/bin/bash
# Only export a unique, transient test document. No access to personal files.
set -euo pipefail
work=$(mktemp -d)
id=
cleanup() {
    if [[ -n $id ]]; then flatpak document-unexport --doc-id "$id"; fi
    rm -rf -- "$work"
}
trap cleanup EXIT
file="$work/日本語 #1.txt"
printf 'LaterStep' >"$file"
printf 'private' >"$work/other"
path=$(flatpak document-export -u -t -r --forbid-write --app=org.gnome.Platform "$file")
id=$(basename "$(dirname "$path")")
[[ $id =~ ^[0-9a-f]+$ ]]
check() {
    flatpak run --command=python3 org.gnome.Platform//50 -c '
import sys
from pathlib import Path
path, original, mode = sys.argv[1:]
assert not Path(original).exists()
p = Path(path)
if mode == "read":
    assert p.read_bytes() == b"LaterStep"
    assert not (p.parent / "other").exists()
    try:
        with p.open("ab"): pass
    except PermissionError: pass
    else: raise RuntimeError("unexpected write access")
else:
    assert not p.exists()
' "$path" "$file" "$1"
}
check read
flatpak document-unexport --doc-id "$id"
id=
check revoked
echo 'PASS Flatpak read-only document and revocation'
