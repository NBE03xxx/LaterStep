# Installing LaterStep 0.4.7

**Unreleased.** After publication, follow the steps below.

Save your work and stop listening and sharing. With 0.4.5 or 0.4.6 and the optional `laterstep-rdp` package installed, open **Desktop Settings → Other → Remote Access** and [update both packages together](update.en.md). If you use only the desktop on 0.4.x, update from **About LaterStep**. Sign out and back in after updating.

**If you use 0.4.0–0.4.4 with the optional package**, sign out of LaterStep and [update both packages from Ubuntu](update.en.md#terminal-instructions).

[日本語](install-0.4.7.md) · [Release notes](notes-0.4.7.en.md)

If you use 0.3.x, upgrade to [0.3.4](install-0.3.4.en.md) first, then use [Desktop Settings](update.en.md) to install the desktop alone. Remote Access is optional.

For Ubuntu 26.04 LTS (amd64) with GDM, we recommend the **prebuilt deb**. Verify the files below before choosing an installation method.

For Debian 13, use the [experimental Debian guide](install-debian.en.md).

## Verify the download

Save the ten files below from **Assets** for v0.4.7 on the [releases page](https://github.com/NBE03xxx/LaterStep/releases). Use a new folder. Skip the automatic source archives.

- `LaterStep.tar.gz`
- `laterstep-session_0.4.7_amd64.deb`
- `laterstep-rdp_0.4.7_amd64.deb`
- `LaterStep-rebuild.tar.xz`
- `mate-polkit_1.26.1-6.dsc`
- `mate-polkit_1.26.1.orig.tar.xz`
- `mate-polkit_1.26.1-6.debian.tar.xz`
- `SHA256SUMS`
- `SHA256SUMS.sig`
- `laterstep-release.pub`

Open a terminal in that directory. Compare the complete fingerprint with one you obtained independently from the maintainer. Stop if you cannot confirm a match.

```bash
ssh-keygen -lf laterstep-release.pub -E sha256
```

After matching the fingerprint, verify the signature and all seven payloads. Proceed only if the last line says PASS.

```bash
(
  set -eu
  signers=$(mktemp)
  trap 'rm -f "$signers"' EXIT
  awk 'NR == 1 && $1 == "ssh-ed25519" { print "NBE03xxx", $1, $2 }' laterstep-release.pub > "$signers"
  ssh-keygen -Y verify -f "$signers" -I NBE03xxx -n laterstep-release -s SHA256SUMS.sig < SHA256SUMS
  sha256sum LaterStep.tar.gz laterstep-session_0.4.7_amd64.deb laterstep-rdp_0.4.7_amd64.deb LaterStep-rebuild.tar.xz \
    mate-polkit_1.26.1-6.dsc mate-polkit_1.26.1.orig.tar.xz mate-polkit_1.26.1-6.debian.tar.xz | cmp - SHA256SUMS
  sha256sum --strict -c SHA256SUMS
  deb=laterstep-session_0.4.7_amd64.deb
  test "$(dpkg-deb -f "$deb" Package)" = laterstep-session
  test "$(dpkg-deb -f "$deb" Version)" = 0.4.7
  test "$(dpkg-deb -f "$deb" Architecture)" = amd64
  test "$(dpkg-deb -f "$deb" X-LaterStep-Platform)" = ubuntu-26.04
  addon=laterstep-rdp_0.4.7_amd64.deb
  test "$(dpkg-deb -f "$addon" Package)" = laterstep-rdp
  test "$(dpkg-deb -f "$addon" Version)" = 0.4.7
  test "$(dpkg-deb -f "$addon" Architecture)" = amd64
  test "$(dpkg-deb -f "$addon" X-LaterStep-Platform)" = ubuntu-26.04
  . /etc/os-release
  test "$ID:$VERSION_ID:$(dpkg --print-architecture)" = ubuntu:26.04:amd64
  echo PASS
)
```

## Installation

For upgrades, follow the [backup and update instructions](update.en.md). For a new installation, choose one of the two methods below.

### Install the prebuilt deb (recommended)

In the verified directory, run the following command and review the changes proposed by APT.

```bash
sudo apt install ./laterstep-session_0.4.7_amd64.deb && laterstep-check
```

Once all required checks pass, sign out and [choose LaterStep at sign-in](gdm.en.md#choose-laterstep-at-sign-in).

### Install from source

Follow the [build instructions](gdm.en.md#build-from-source) to extract `LaterStep.tar.gz` and install your locally built `target/laterstep-session.deb`.

### Rebuild the distributed executable (developers)

Use `LaterStep-rebuild.tar.xz` and the [rebuild instructions](rebuild.en.md) to reproduce the executable with the distribution build inputs. The Plasma blur protocol and its bindings are covered by LGPL 2.1 or later. See the [notice](../packaging/plasma-notice.txt) and [license](../third_party/LGPL-2.1.txt).

## Optional Remote Access

Desktop Sharing requires someone to sign in to LaterStep on the host and approve each connection. Remote login is a goal for 0.5.0 and later.

After signing in to LaterStep 0.4.7, open **Desktop Settings → Other → Remote Access → Install…**. Authenticate on the host and sign out and back in. Listening stays off until you start it. See [package management](update.en.md#terminal-instructions) if dependencies are missing. An SSH connection is also required. See [Windows and Remmina instructions](remote-access.en.md).
