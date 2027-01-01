#!/bin/bash
# Local verification only. No release keys, uploads or host installation.
set -euo pipefail
umask 077
if [[ $# != 2 && ( $# != 3 || $3 != --candidate ) ]]; then
    echo "usage: $0 UBUNTU_INPUTS NEW_OUTPUT_DIRECTORY [--candidate]" >&2
    exit 2
fi
inputs=$(realpath "$1")
mkdir "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
# Use the exact material supplied to the recipient, including path overrides.
python3 packaging/rebuild-kit.py "$out/LaterStep-rebuild.tar.xz"
tar -xf "$out/LaterStep-rebuild.tar.xz" -C "$work"
mkdir "$work/LaterStep/target"
if [[ -d target/kms-deps ]]; then ln -s "$PWD/target/kms-deps" "$work/LaterStep/target/kms-deps"; fi
(
    cd "$work/LaterStep"
    unset CARGO_TARGET_DIR CARGO_ENCODED_RUSTFLAGS RUSTFLAGS
    export CARGO_HOME="$work/cargo" CARGO_NET_OFFLINE=true
    export MATE_DEB="$inputs/mate-polkit_1.26.1-6_amd64.deb"
    if [[ ${3:-} == --candidate ]]; then
        bash scripts/build-rdp-package.sh --candidate
    else
        bash scripts/build-session.sh
        bash scripts/build-rdp-package.sh --rebuild-helper
    fi
    (cd target && sha256sum --strict -c laterstep-rdp.deb.sha256)
    bash scripts/test-session-package.sh
    cd target
    sha256sum --strict -c laterstep-session.deb.sha256
)
deb="$work/LaterStep/target/laterstep-session.deb"
version=$(dpkg-deb -f "$deb" Version)
[[ $(dpkg-deb -f "$deb" Package) == laterstep-session ]]
if [[ ${3:-} == --candidate ]]; then
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
else
    [[ $version == *~local* ]]
fi
[[ $(dpkg-deb -f "$deb" Architecture) == amd64 ]]
dpkg-deb -x "$deb" "$work/root"
doc=$work/root/usr/share/doc/laterstep-session
cmp "$doc/plasma-notice.txt" packaging/plasma-notice.txt
cmp "$doc/LGPL-2.1.txt" third_party/LGPL-2.1.txt
cmp "$work/root/usr/libexec/laterstep/laterstep" "$work/LaterStep/target/release/laterstep"
python3 packaging/notices.py --require-reviewed >"$work/notices"
gzip -dc "$doc/dependencies.txt.gz" | cmp - "$work/notices"
(
    cd "$inputs"
    gpgv --keyring /usr/share/keyrings/ubuntu-archive-keyring.gpg InRelease
    for field in source/Sources.xz binary-amd64/Packages.xz; do
        awk -v path="universe/$field" -v name="${field#*/}" \
            'length($1)==64 && $3==path {print $1"  "name}' InRelease | sha256sum --strict -c -
    done
    xzcat Sources.xz | awk 'BEGIN{RS=""}/^Package: mate-polkit\n/{print}' >"$work/src"
    xzcat Packages.xz | awk 'BEGIN{RS=""}/^Package: mate-polkit\n/{print}' >"$work/bin"
    for file in "$work/src" "$work/bin" "$doc/mate-polkit.source"; do
        grep -Fxq 'Version: 1.26.1-6' "$file"
    done
    agent=mate-polkit_1.26.1-6_amd64.deb
    awk -v name="$agent" '$1=="SHA256:"{print $2"  "name}' "$work/bin" | sha256sum --strict -c -
    grep -Fxq "$(sha256sum "$agent")" "$doc/mate-polkit.source"
    dpkg-deb -x "$agent" "$work/mate"
    exe=polkit-mate-authentication-agent-1
    cmp "$work/mate/usr/libexec/$exe" "$work/root/usr/libexec/laterstep/$exe"
    cmp "$work/mate/usr/share/doc/mate-polkit/copyright" "$doc/mate-polkit.copyright"
    for f in mate-polkit_1.26.1-{6.dsc,6.debian.tar.xz} mate-polkit_1.26.1.orig.tar.xz; do
        awk -v name="$f" 'length($1)==64 && $3==name{print $1"  "name}' "$work/src" | sha256sum --strict -c -
        cp "$f" "$out/"
    done
)
cp "$deb" "$out/laterstep-session_${version}_amd64.deb"
addon="$work/LaterStep/target/laterstep-rdp.deb"
[[ $(dpkg-deb -f "$addon" Version) == "$version" ]]
cp "$addon" "$out/laterstep-rdp_${version}_amd64.deb"
cd "$out"
LC_ALL=C sha256sum laterstep-session_*.deb laterstep-rdp_*.deb LaterStep-rebuild.tar.xz mate-polkit_* >SHA256SUMS
ssh-keygen -q -t ed25519 -N '' -C test-only -f "$work/temp"
cp "$work/temp.pub" TEST-ONLY.pub
echo "tester $(cat TEST-ONLY.pub)" >"$work/signers"
ssh-keygen -Y sign -f "$work/temp" -n laterstep-test SHA256SUMS
ssh-keygen -Y verify -f "$work/signers" -I tester -n laterstep-test -s SHA256SUMS.sig <SHA256SUMS
sha256sum --strict -c SHA256SUMS
echo "PASS local test only. No release signed."
