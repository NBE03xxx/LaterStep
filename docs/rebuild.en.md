# Rebuilding and relinking LaterStep

[日本語](rebuild.md)

[0.4.6 installation](install-0.4.6.en.md) · [0.4.7 installation (unreleased)](install-0.4.7.en.md)

For the 0.4.0 through 0.4.7 kits, install `libeis-dev libei-dev freerdp3-dev libwinpr3-dev` as well. The kit includes build.rs, src/eis.c, preview/rdp.c and preview/server.py. After extracting the kit and setting CARGO_HOME as below, run `bash scripts/build-rdp-package.sh --candidate` to rebuild both Ubuntu packages under target. Building the packages also needs the Ubuntu mate-polkit deb. Set MATE_DEB to its absolute path for an offline build. The helper uses system libraries and ships FreeRDP NOTICE and Apache-2.0.

[Debian 13 rebuild test](rebuild-debian.en.md)

This kit rebuilds the LaterStep executable for Ubuntu 26.04 amd64. The independent MATE authentication agent has separate source files. [Verify 0.2.0](install-0.2.0.en.md), [0.2.1](install-0.2.1.en.md), [0.2.2](install-0.2.2.en.md), [0.2.3](install-0.2.3.en.md), [0.2.4](install-0.2.4.en.md), [0.2.5](install-0.2.5.en.md), [0.2.6](install-0.2.6.en.md), [0.2.7](install-0.2.7.en.md), [0.2.8](install-0.2.8.en.md), [0.2.9](install-0.2.9.en.md), [0.2.10](install-0.2.10.en.md), [0.3.0](install-0.3.0.en.md), [0.3.1](install-0.3.1.en.md), [0.3.2](install-0.3.2.en.md), [0.3.3](install-0.3.3.en.md), [0.3.4](install-0.3.4.en.md), [0.4.0](install-0.4.0.en.md), [0.4.1](install-0.4.1.en.md), [0.4.2](install-0.4.2.en.md), [0.4.3](install-0.4.3.en.md), [0.4.4](install-0.4.4.en.md), [0.4.5](install-0.4.5.en.md), or [0.4.6](install-0.4.6.en.md) first.

## Preparation

Verify the bundle and its signature first. Install Rust, Cargo and the [Ubuntu development dependencies](gdm.en.md#build-dependencies). See BUILD-TOOLS.txt for the toolchain used. Use Python 3.12 or newer. Run in a clean directory as an ordinary user. No registry access is needed after installing the prerequisites.

```bash
tar -xf LaterStep-rebuild.tar.xz
cd LaterStep
export CARGO_HOME="$PWD/.rebuild-cargo"
bash scripts/build-session.sh --binary-only
```

The output is `target/release/laterstep`. Nothing is installed. The registry directory contains the locked Rust sources for this platform, including wayland-scanner and wayland-protocols-plasma.

## Included sources

Of the 172 dependencies, 166 archives are intact. Six local overrides in reduced omit 77 test assets, images and WebGL extension files. Retained files are byte-for-byte originals. See the [inventory](rebuild-audit.tsv), [exclusions](../packaging/rebuild-exclude.txt) and [ANGLE license](../third_party/ANGLE-BSD.txt). Cargo.lock.upstream records original checksums. Use the included Cargo.lock and .cargo/config.toml together for this KMS build.

## Editing the protocol

Run once per fresh copy. This checks the original archive and switches only Plasma to a local path. Edit the XML at the printed path. Preserve the notices and mark modified files with the changes and date if redistributing them.

```bash
python3 scripts/edit-plasma.py
```

After each edit, rebuild the protocol crate to force the generator to read the XML, then relink.

```bash
cargo clean --frozen --release -p wayland-protocols-plasma
bash scripts/build-session.sh --binary-only
```

[Terms and attribution](../packaging/plasma-notice.txt) · [LGPL 2.1](../third_party/LGPL-2.1.txt) · [MIT](../LICENSE)
