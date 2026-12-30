#!/bin/bash
# Isolated, staged source candidate only. Never sign with a release key.
set -euo pipefail
umask 077
[[ $# == 2 ]] || { echo "usage: $0 MATE_INPUTS NEW_OUTPUT_DIRECTORY" >&2; exit 2; }
. /etc/os-release
[[ $ID == debian && $VERSION_ID == 13 && $(dpkg --print-architecture) == amd64 ]]
inputs=$(realpath "$1")
mkdir "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/.."
[[ -z $(git rev-parse --show-prefix) ]]
tree=$(git write-tree)
[[ $(git ls-files AGENTS.md) == "" ]]
git diff --quiet
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
agent=mate-polkit_1.26.1-4+b1_amd64.deb
sources=(mate-polkit_1.26.1-4.dsc mate-polkit_1.26.1.orig.tar.xz mate-polkit_1.26.1-4.debian.tar.xz)
# Fixed from authenticated trixie Packages and Sources. Review together on version changes.
(
    cd "$inputs"
    sha256sum --strict -c - <<'SUMS'
c1b73ddb68981308d266d228fb59b42ea28049a4c0e7eb55a07d923f3260158b  mate-polkit_1.26.1-4+b1_amd64.deb
d7085911b908007004d8826dc7d74b5ac4e6be590bba0909fafac27f181c456f  mate-polkit_1.26.1-4.dsc
55f54cd4bf15293a9a1ba0de645223401b48c10aedd5f4d650a8d4bb6a27b7e8  mate-polkit_1.26.1.orig.tar.xz
31daefa55413802e8a4023d5fd1f5cf5721454e1e7782d8bcfb8ff06dd20d45a  mate-polkit_1.26.1-4.debian.tar.xz
SUMS
    dpkg-deb -x "$agent" "$work/mate"
    cp "${sources[@]}" "$out/"
)
tar -xOf "$out/mate-polkit_1.26.1.orig.tar.xz" --wildcards '*/COPYING' | cmp - third_party/mate-polkit-LGPL-2.txt
git archive --format=tar.gz --prefix=LaterStep/ -o "$out/LaterStep.tar.gz" "$tree"
python3 packaging/rebuild-kit.py "$out/LaterStep-rebuild.tar.xz"
tar -xf "$out/LaterStep-rebuild.tar.xz" -C "$work"
(
    cd "$work/LaterStep"
    unset CARGO_TARGET_DIR CARGO_ENCODED_RUSTFLAGS RUSTFLAGS
    export CARGO_HOME="$work/cargo" CARGO_NET_OFFLINE=true
    bash scripts/build-session.sh --debian13
    bash scripts/test-session-package.sh
    python3 packaging/notices.py --require-reviewed >"$work/notices"
)
deb="$work/LaterStep/target/laterstep-session.deb"
version=$(dpkg-deb -f "$deb" Version)
[[ $version == *~local*+deb13 ]]
dpkg-deb -x "$deb" "$work/root"
doc=$work/root/usr/share/doc/laterstep-session
gzip -dc "$doc/dependencies.txt.gz" | cmp - "$work/notices"
exe=polkit-mate-authentication-agent-1
cmp "$work/mate/usr/libexec/$exe" "$work/root/usr/libexec/laterstep/$exe"
cmp "$work/mate/usr/share/doc/mate-polkit/copyright" "$doc/mate-polkit.copyright"
name="laterstep-session_${version}_amd64.deb"
cp "$deb" "$out/$name"
cd "$out"
sha256sum LaterStep.tar.gz "$name" LaterStep-rebuild.tar.xz "${sources[@]}" >SHA256SUMS
ssh-keygen -q -t ed25519 -N '' -C test-only -f "$work/temp"
cp "$work/temp.pub" TEST-ONLY.pub
ssh-keygen -lf TEST-ONLY.pub -E sha256
echo "tester $(cat TEST-ONLY.pub)" >"$work/signers"
ssh-keygen -Y sign -f "$work/temp" -n laterstep-test SHA256SUMS
ssh-keygen -Y verify -f "$work/signers" -I tester -n laterstep-test -s SHA256SUMS.sig <SHA256SUMS
sha256sum --strict -c SHA256SUMS
echo "PASS Debian rehearsal only. No release signed."
