#!/bin/bash
# Local session package for Ubuntu 26.04. No install scripts or service restarts.
set -euo pipefail
cd "$(dirname "$0")/.."
lib="$PWD/target/kms-deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
if [[ -f $lib/pkgconfig/libseat.pc ]]; then
    export LIBRARY_PATH="$lib" LD_LIBRARY_PATH="$lib" PKG_CONFIG_PATH="$lib/pkgconfig"
fi
# Avoid embedding the build user's home and checkout paths in panic locations.
RUSTFLAGS=${RUSTFLAGS:-}
flags=${CARGO_ENCODED_RUSTFLAGS:-${RUSTFLAGS// /$'\x1f'}}
for prefix in "$HOME=/build/home" "${CARGO_HOME:-$HOME/.cargo}=/build/cargo" "$PWD=/build/laterstep"; do
    flags="${flags:+$flags$'\x1f'}--remap-path-prefix=$prefix"
done
export CARGO_ENCODED_RUSTFLAGS=$flags
cargo build --locked --release --features kms
umask 022
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(date +%s)}
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
# Keep the beta newer than legacy ~local snapshots and older than 0.1.0.
version=${version/-beta./~preview.beta.}
version="$version~local$(date -u -d "@$SOURCE_DATE_EPOCH" +%Y%m%d%H%M%S)"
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
doc="$root/usr/share/doc/laterstep-session"
# The distro's mate-polkit-common installs a global autostart entry. Take
# only the unmodified agent and its notices from Ubuntu's verified archive.
agent=polkit-mate-authentication-agent-1
(
    cd "$work"
    apt-get -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources \
        -o Dir::Etc::sourceparts=- download mate-polkit
    archive=(mate-polkit_*.deb)
    [[ ${#archive[@]} == 1 && $(dpkg-deb -f "$archive" Package) == mate-polkit ]]
    dpkg-deb -x "$archive" mate
    install -Dm755 "mate/usr/libexec/$agent" "$root/usr/libexec/laterstep/$agent"
    install -m644 mate/usr/share/doc/mate-polkit/copyright "$doc/mate-polkit.copyright"
    {
        dpkg-deb -f "$archive" Package Version Architecture
        sha256sum "$archive"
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
Section: x11
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Architecture: $(dpkg --print-architecture)
Maintainer: LaterStep contributors <laterstep@localhost>
Depends: ${depends#shlibs:Depends=}, xwayland, xkb-data, libegl1, libgles2, libwayland-client0, libwayland-egl1, systemd, swaylock, polkitd, accountsservice, dbus-bin, dbus-daemon, xdg-desktop-portal, xdg-desktop-portal-gtk, python3, python3-gi, python3-gi-cairo, gir1.2-gtk-4.0, gir1.2-gtk-3.0
Recommends: pipewire-bin, gstreamer1.0-tools, gstreamer1.0-plugins-base, gstreamer1.0-pipewire, ibus, ibus-gtk4, ibus-gtk3, ibus-mozc, mozc-utils-gui, gir1.2-ibus-1.0, fonts-noto-cjk, python3-dbus, gir1.2-gdkpixbuf-2.0
Suggests: xvfb, xauth, python3-xlib, wmclock, wireplumber, pipewire, upower, power-profiles-daemon, bluez, blueman, network-manager, nm-connection-editor, gnome-text-editor
Description: LaterStep Wayland desktop session for a local installation
 Adds a separate session to the login screen without replacing Ubuntu.
META
dpkg-deb --root-owner-group --build "$root" "$work/laterstep-session.deb"
(cd "$work" && sha256sum laterstep-session.deb >laterstep-session.deb.sha256)
mv "$work"/laterstep-session.deb{,.sha256} target/
echo "target/laterstep-session.deb ($version)"
