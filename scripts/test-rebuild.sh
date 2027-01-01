#!/bin/bash
# Only for a locally created rehearsal bundle. Never execute an untrusted archive.
set -euo pipefail
umask 077
if [[ $# != 2 ]]; then echo "usage: $0 TEST_BUNDLE EXPECTED_TEST_FINGERPRINT" >&2; exit 2; fi
bundle=$(realpath "$1")
cd "$(dirname "$0")/.."
base=$PWD
mkdir -p target
work=$(mktemp -d "$base/target/relink.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
(
    cd "$bundle"
    [[ $(ssh-keygen -lf TEST-ONLY.pub -E sha256 | awk '{print $2}') == "$2" ]]
    echo "tester $(cat TEST-ONLY.pub)" >"$work/allowed"
    ssh-keygen -Y verify -f "$work/allowed" -I tester -n laterstep-test -s SHA256SUMS.sig <SHA256SUMS
    files=(laterstep-session_*.deb)
    [[ ${#files[@]} == 1 ]]
    if [[ ${files[0]} == *+deb13_amd64.deb ]]; then
        [[ $(find . -mindepth 1 -maxdepth 1 | wc -l) == 9 ]]
        sha256sum LaterStep.tar.gz "${files[0]}" LaterStep-rebuild.tar.xz \
            mate-polkit_1.26.1-4.dsc mate-polkit_1.26.1.orig.tar.xz \
            mate-polkit_1.26.1-4.debian.tar.xz | cmp - SHA256SUMS
        version=$(dpkg-deb -f "${files[0]}" Version)
        [[ "${files[0]}" == "laterstep-session_${version}_amd64.deb" ]]
        [[ $(dpkg-deb -f "${files[0]}" Package) == laterstep-session ]]
        [[ $(dpkg-deb -f "${files[0]}" Architecture) == amd64 ]]
        [[ $(dpkg-deb -f "${files[0]}" X-LaterStep-Platform) == debian-13 ]]
    else
        addon=${files[0]/laterstep-session/laterstep-rdp}
        LC_ALL=C sha256sum "${files[0]}" "$addon" LaterStep-rebuild.tar.xz mate-polkit_* | cmp - SHA256SUMS
    fi
    if [[ -n ${addon:-} ]]; then
        dpkg-deb -x "$addon" "$work/helper"
        cp "${files[0]}" "$work/base.deb"
    fi
    dpkg-deb -x "${files[0]}" "$work/deb"
    tar -xf LaterStep-rebuild.tar.xz -C "$work"
)
cd "$work/LaterStep"
test ! -e target
test ! -e AGENTS.md
test ! -e .git
mkdir target
if [[ -d $base/target/kms-deps ]]; then ln -s "$base/target/kms-deps" target/kms-deps; fi
unset CARGO_TARGET_DIR CARGO_ENCODED_RUSTFLAGS RUSTFLAGS
export CARGO_HOME="$work/empty-cargo" CARGO_NET_OFFLINE=true
bin=target/release/laterstep
original="$work/deb/usr/libexec/laterstep/laterstep"
if [[ -f $work/base.deb ]]; then
    cp "$work/base.deb" target/laterstep-session.deb
    bash scripts/build-rdp-package.sh --rebuild-helper
    dpkg-deb -x target/laterstep-rdp.deb "$work/rebuilt"
    diff -r "$work/helper/usr" "$work/rebuilt/usr"
    echo 'PASS rebuilt optional helper and notices'
fi
marker=laterstep_rebuild_probe
bash scripts/build-session.sh --binary-only
for f in "$original" "$bin"; do
    grep -aq org_kde_kwin_blur_manager_interface "$f"
    if grep -aq "$marker" "$f"; then exit 1; fi
done
if cmp -s "$original" "$bin"; then echo 'Identical executable'; else echo 'Executable bytes differ'; fi
sha256sum "$original" "$bin" | cut -d' ' -f1
xml=$(python3 scripts/edit-plasma.py)
sed -i '/<request name="unset">/i\      <request name="laterstep_rebuild_probe"/>' "$xml"
cargo clean --frozen --release -p wayland-protocols-plasma
bash scripts/build-session.sh --binary-only
grep -aq "$marker" "$bin"
echo 'PASS offline build and modified Plasma relink'
