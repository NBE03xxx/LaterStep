# Installing LaterStep 0.2.10

[日本語](install-0.2.10.md) · [Release notes](notes-0.2.10.en.md)

The release page and update will be available after v0.2.10 is published.

For Ubuntu 26.04 LTS (amd64) with GDM, we recommend the **prebuilt deb**. Verify the files below before choosing an installation method.

## Verify the download

Open [LaterStep v0.2.10](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.10) on GitHub and save the following nine files from **Assets** in a new directory. Skip the two source archives generated automatically by GitHub.

- `LaterStep.tar.gz`
- `laterstep-session_0.2.10_amd64.deb`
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

After matching the fingerprint, verify the signature and all six payloads. Proceed only if the last line says PASS.

```bash
(
  set -eu
  signers=$(mktemp)
  trap 'rm -f "$signers"' EXIT
  awk 'NR == 1 && $1 == "ssh-ed25519" { print "NBE03xxx", $1, $2 }' laterstep-release.pub > "$signers"
  ssh-keygen -Y verify -f "$signers" -I NBE03xxx -n laterstep-release -s SHA256SUMS.sig < SHA256SUMS
  sha256sum LaterStep.tar.gz laterstep-session_0.2.10_amd64.deb LaterStep-rebuild.tar.xz \
    mate-polkit_1.26.1-6.dsc mate-polkit_1.26.1.orig.tar.xz mate-polkit_1.26.1-6.debian.tar.xz | cmp - SHA256SUMS
  sha256sum --strict -c SHA256SUMS
  echo PASS
)
```

## Installation

For upgrades, follow the [backup and update instructions](update.en.md). For a new installation, choose one of the two methods below.

### Install the prebuilt deb (recommended)

In the verified directory, run the following command and review the changes proposed by APT.

```bash
sudo apt install ./laterstep-session_0.2.10_amd64.deb && laterstep-check
```

Once all required checks pass, sign out and [choose LaterStep at sign-in](gdm.en.md#choose-laterstep-at-sign-in).

### Install from source

Follow the [build instructions](gdm.en.md#build-from-source) to extract `LaterStep.tar.gz` and install your locally built `target/laterstep-session.deb`.

### Rebuild the distributed executable (developers)

Use `LaterStep-rebuild.tar.xz` and the [rebuild instructions](rebuild.en.md) to reproduce the executable with the distribution build inputs. The Plasma blur protocol and its bindings are covered by LGPL 2.1 or later. See the [notice](../packaging/plasma-notice.txt) and [license](../third_party/LGPL-2.1.txt).
