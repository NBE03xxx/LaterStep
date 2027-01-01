#!/bin/bash
# Local session package for Ubuntu 26.04 or an opt-in Debian 13 trial. No install scripts or service restarts.
set -euo pipefail
cd "$(dirname "$0")/.."
. /etc/os-release
platform=Ubuntu
agent_package=mate-polkit
apt_options=(-o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources -o Dir::Etc::sourceparts=-)
if [[ ${1:-} == --debian13 ]]; then
    if [[ $# != 1 || $ID != debian || ${VERSION_ID:-} != 13 || $(dpkg --print-architecture) != amd64 ]]; then
        echo "The Debian 13 trial requires Debian 13 amd64." >&2
        exit 2
    fi
    platform="Debian 13"
    agent_package=mate-polkit=1.26.1-4+b1
    apt_options=()
elif [[ $ID == debian && ${1:-} != --binary-only ]]; then
    echo "For a local Debian 13 build use --debian13." >&2
    exit 2
fi
lib="$PWD/target/kms-deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
if [[ $ID == ubuntu && -f $lib/pkgconfig/libseat.pc ]]; then
    export LIBRARY_PATH="$lib" LD_LIBRARY_PATH="$lib" PKG_CONFIG_PATH="$lib/pkgconfig"
fi
# Avoid embedding the build user's home and checkout paths in panic locations.
RUSTFLAGS=${RUSTFLAGS:-}
flags=${CARGO_ENCODED_RUSTFLAGS:-${RUSTFLAGS// /$'\x1f'}}
for prefix in "$HOME=/build/home" "${CARGO_HOME:-$HOME/.cargo}=/build/cargo" "$PWD=/build/laterstep"; do
    flags="${flags:+$flags$'\x1f'}--remap-path-prefix=$prefix"
done
# The offline registry is unpacked under a different, location-dependent ID.
# Keep compiler source locations consistent with the original crates.io build.
if [[ -f registry/original-source.txt ]]; then
    read -r original < registry/original-source.txt
    [[ $original =~ ^index\.crates\.io-[0-9a-f]{16}$ ]]
    source_dir=$(cargo metadata --frozen --features kms --format-version 1 \
        --filter-platform x86_64-unknown-linux-gnu | python3 -c '
import json, pathlib, sys
p, = [p for p in json.load(sys.stdin)["packages"] if p["name"] == "wayland-scanner"]
print(pathlib.Path(p["manifest_path"]).parents[1])')
    flags+=$'\x1f'"--remap-path-prefix=$source_dir=/build/cargo/registry/src/$original"
fi
export CARGO_ENCODED_RUSTFLAGS=$flags
features=kms
if [[ $ID == ubuntu && $VERSION_ID == 26.04 && $(dpkg --print-architecture) == amd64 ]]; then
    features=kms,remote-session
fi
case ${1:-} in
    --remote-dev)
        [[ $ID == ubuntu && $VERSION_ID == 26.04 && $(dpkg --print-architecture) == amd64 ]]
        cargo build --locked --release --features kms,remote-session ;;
    --binary-only) cargo build --frozen --release --features "$features"; exit ;;
    --candidate)
        [[ $features == kms,remote-session ]]
        test -f Cargo.lock.upstream && test -f registry/original-source.txt || {
            echo "Build the distribution candidate inside the reviewed rebuild kit." >&2
            exit 2
        }
        cargo build --frozen --release --features "$features" ;;
    ""|--debian13) cargo build --locked --release --features "$features" ;;
    *) echo 'Usage: build-session.sh [--binary-only|--candidate|--debian13|--remote-dev]' >&2; exit 2 ;;
esac
umask 022
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(date +%s)}
if [[ ${1:-} == --candidate ]]; then
    version=$(python3 -I -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
else
    version=$(python3 -I scripts/session-version.py)
fi
if [[ ${1:-} == --debian13 ]]; then version+=+deb13; fi
out=target
if [[ ${1:-} == --remote-dev ]]; then
    version="${version%%~*}~dev${SOURCE_DATE_EPOCH}"
    out=target/remote-dev
    mkdir -p "$out"
fi
dpkg --validate-version "$version"
work=$(mktemp -d "$PWD/target/session.XXXXXXXX")
root="$work/debian/laterstep-session"
mkdir -p "$root"
trap 'rm -rf -- "$work"' EXIT
chmod 755 "$root"
# GDM's DesktopNames session key is not in desktop-file-utils' application schema.
grep -Fxq 'DesktopNames=LaterStep' packaging/laterstep.desktop
sed '/^DesktopNames=LaterStep$/d' packaging/laterstep.desktop >"$root/check.desktop"
desktop-file-validate "$root/check.desktop"
rm "$root/check.desktop"
install -Dm755 target/release/laterstep "$root/usr/libexec/laterstep/laterstep"
install -Dm755 packaging/session "$root/usr/libexec/laterstep/session"
install -Dm644 packaging/laterstep.desktop "$root/usr/share/wayland-sessions/laterstep.desktop"
install -Dm644 portal/laterstep.portal "$root/usr/share/xdg-desktop-portal/portals/laterstep.portal"
install -Dm644 packaging/laterstep-portals.conf "$root/usr/share/xdg-desktop-portal/laterstep-portals.conf"
install -Dm644 packaging/laterstep-session.target "$root/usr/lib/systemd/user/laterstep-session.target"
install -Dm644 LICENSE "$root/usr/share/doc/laterstep-session/copyright"
install -Dm644 third_party/Smithay-MIT.txt "$root/usr/share/doc/laterstep-session/Smithay-MIT.txt"
install -Dm755 packaging/laterstep-check "$root/usr/bin/laterstep-check"
install -Dm755 scripts/session-update.py "$root/usr/bin/laterstep-update"
install -Dm644 src/backup.py "$root/usr/libexec/laterstep/backup.py"
install -Dm644 src/updates.py "$root/usr/libexec/laterstep/updates.py"
doc="$root/usr/share/doc/laterstep-session"
install -m644 packaging/plasma-notice.txt third_party/LGPL-2.1.txt "$doc/"
printf '\n' >>"$doc/copyright"
cat packaging/plasma-notice.txt >>"$doc/copyright"
# The distro's mate-polkit-common installs a global autostart entry. Take
# only the unmodified agent and its notices from the selected distribution archive.
agent=polkit-mate-authentication-agent-1
(
    cd "$work"
    if [[ $ID == ubuntu && -n ${MATE_DEB:-} ]]; then
        cp "$MATE_DEB" mate-polkit_1.26.1-6_amd64.deb
        echo "8bd42ddf19e59ed59d537da2928c5e8ad0100343595032dc73d444eaaef09d6b  mate-polkit_1.26.1-6_amd64.deb" | sha256sum -c -
    else
        apt-get "${apt_options[@]}" download "$agent_package"
    fi
    archive=(mate-polkit_*.deb)
    [[ ${#archive[@]} == 1 && $(dpkg-deb -f "${archive[0]}" Package) == mate-polkit ]]
    if [[ $ID == debian ]]; then
        echo "c1b73ddb68981308d266d228fb59b42ea28049a4c0e7eb55a07d923f3260158b  ${archive[0]}" | sha256sum --strict -c -
        install -m644 "$OLDPWD/third_party/mate-polkit-LGPL-2.txt" "$doc/"
        printf '\n' >>"$doc/copyright"
        cat "$OLDPWD/packaging/mate-polkit-notice.txt" >>"$doc/copyright"
    fi
    dpkg-deb -x "${archive[0]}" mate
    install -Dm755 "mate/usr/libexec/$agent" "$root/usr/libexec/laterstep/$agent"
    install -m644 mate/usr/share/doc/mate-polkit/copyright "$doc/mate-polkit.copyright"
    {
        dpkg-deb -f "${archive[0]}" Package Version Architecture
        sha256sum "${archive[0]}"
    } >"$doc/mate-polkit.source"
)
# Validate the standard fields separately from our session identifier.
grep -Fxq 'OnlyShowIn=LaterStep;' packaging/org.laterstep.Help.desktop
sed '/^OnlyShowIn=LaterStep;$/d' packaging/org.laterstep.Help.desktop >"$work/help.desktop"
desktop-file-validate "$work/help.desktop"
install -Dm755 packaging/laterstep-help "$root/usr/bin/laterstep-help"
install -Dm644 packaging/org.laterstep.Help.desktop "$root/usr/share/applications/org.laterstep.Help.desktop"
python3 scripts/build-help.py "$doc/help.html"
install -m644 docs/quickstart.{ja,en}.md docs/quickstart.{ja,en}.svg "$doc/"
python3 packaging/notices.py | gzip -n -9 >"$doc/dependencies.txt.gz"
mkdir -m755 "$root/DEBIAN"
echo 'Source: laterstep

Package: laterstep-session
Architecture: any' >"$work/debian/control"
depends=$(cd "$work" && unset LD_LIBRARY_PATH && dpkg-shlibdeps -O -edebian/laterstep-session/usr/libexec/laterstep/laterstep -e"debian/laterstep-session/usr/libexec/laterstep/$agent")
[[ $depends == shlibs:Depends=lib* ]]
(cd "$root" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 md5sum >DEBIAN/md5sums)
cat >"$root/DEBIAN/control" <<META
Package: laterstep-session
Version: $version
X-LaterStep-Platform: $ID-$VERSION_ID
Section: x11
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Architecture: $(dpkg --print-architecture)
Maintainer: LaterStep contributors <laterstep@localhost>
Depends: ${depends#shlibs:Depends=}, xwayland, xkb-data, libegl1, libgles2, libwayland-client0, libwayland-egl1, systemd, swaylock, polkitd, accountsservice, dbus-bin, dbus-daemon, xdg-desktop-portal, xdg-desktop-portal-gtk, openssh-client, sudo, pkexec, procps, libnotify-bin, python3, python3-gi, python3-gi-cairo, gir1.2-gtk-4.0, gir1.2-gtk-3.0, gir1.2-nm-1.0
Recommends: udisks2, pipewire-bin, gstreamer1.0-tools, gstreamer1.0-plugins-base, gstreamer1.0-pipewire, ibus, ibus-gtk4, ibus-gtk3, ibus-mozc, mozc-utils-gui, gir1.2-ibus-1.0, fonts-noto-cjk, python3-dbus, gir1.2-gdkpixbuf-2.0
Suggests: nautilus, gnome-disk-utility, xvfb, xauth, python3-xlib, wmclock, wireplumber, pipewire, upower, power-profiles-daemon, bluez, blueman, network-manager, nm-connection-editor, gnome-text-editor
Description: LaterStep Wayland desktop session for $platform
 Adds a separate session to the login screen without replacing $platform.
 Includes Plasma blur protocol bindings (LGPL-2.1-or-later).
 See /usr/share/doc/laterstep-session/plasma-notice.txt.
META
if [[ $features == kms,remote-session ]]; then
    echo "Provides: laterstep-rdp-abi-1" >>"$root/DEBIAN/control"
fi
dpkg-deb --root-owner-group --build "$root" "$work/laterstep-session.deb"
(cd "$work" && sha256sum laterstep-session.deb >laterstep-session.deb.sha256)
mv "$work"/laterstep-session.deb{,.sha256} "$out/"
echo "$out/laterstep-session.deb ($version)"
