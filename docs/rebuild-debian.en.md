# Rebuild test for Debian 13 amd64

[日本語](rebuild-debian.md) · [Debian 13 trial](install-debian.en.md)

Debian support is experimental. Use a verified test set. A test signature does not authenticate an official release. No installation on the host is necessary.

## Preparation

Enable trixie, trixie-security, trixie-updates and trixie-backports in a Debian 13 test VM. Check compiler and package versions against BUILD-TOOLS.txt after extraction.

To compare binaries, check the `x11-dl` entries in BUILD-TOOLS.txt. For each module, the result of a command such as `pkg-config --variable=libdir xi` is recorded as `standard` (`/usr/lib/x86_64-linux-gnu`), `other` (another path), or `unavailable`. Optional development packages can change generated code. Match the detected libraries and build in a fresh directory before comparing binaries.

```bash
sudo apt-get update
sudo apt-get install -t trixie-backports --no-install-recommends rustc cargo
sudo apt-get install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl-dev libgles-dev libglib2.0-dev libcairo2-dev libpango1.0-dev \
  libgdk-pixbuf-2.0-dev libseat-dev libinput-dev libudev-dev libpixman-1-dev \
  libgbm-dev libdrm-dev dpkg-dev desktop-file-utils python3 gzip openssh-client fakeroot
```

To match the trial build environment, also install these optional development packages.

```bash
sudo apt-get install libxi-dev libxcursor-dev libxinerama-dev libxrandr-dev libxtst-dev
```

## Rebuilding LaterStep

Place the verified LaterStep-rebuild.tar.xz in an empty directory. Run as a regular user. Once prerequisites are installed, the application can be built offline.

```bash
tar -xf LaterStep-rebuild.tar.xz
cd LaterStep
export CARGO_HOME="$PWD/.rebuild-cargo" CARGO_NET_OFFLINE=true
bash scripts/build-session.sh --binary-only
```

The executable is target/release/laterstep. The [dependency inventory and exclusions](rebuild.en.md#included-sources) and [XML editing and relinking steps](rebuild.en.md#editing-the-protocol) are shared with Ubuntu. Keep the original archive and edit a working copy.

## Authentication agent

The separate MATE agent comes with its corresponding dsc, orig.tar.xz and debian.tar.xz files. Place the three files in another directory and enable deb-src for trixie. Build dependencies require network access.

```bash
sudo apt-get update
sudo apt-get build-dep mate-polkit=1.26.1-4
dpkg-source -x mate-polkit_1.26.1-4.dsc source
cd source
dpkg-buildpackage -b -us -uc
```

LaterStep includes the official Debian binary from 1.26.1-4+b1. Build environments can produce different outputs. There is no need to install the rebuilt packages.

[Notices](../packaging/mate-polkit-notice.txt) · [MATE license](../third_party/mate-polkit-LGPL-2.txt) · [Plasma license](../third_party/LGPL-2.1.txt)
