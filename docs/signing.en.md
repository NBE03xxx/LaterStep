# Release key policy and older source signatures

[日本語](signing.md)

## Release key policy

LaterStep has used the same dedicated Ed25519 release key since 0.1.0-beta.1 and retains it across releases. Its fingerprint is `SHA256:7NWFGtKgxmJqslLK/NrBPl1ONPJlcU4aZWv/L+Lc2kE`. On first use, confirm it through a trusted channel independent of GitHub.

- For every release, the maintainer verifies the signature and fingerprint and checks the public key against the key pinned in the updater. Once a year, the maintainer reviews private key storage, access permissions and the security of the key and signature scheme.
- For a planned change, while the old key is still trusted, the maintainer prepares a transition release that trusts the new key, tests upgrades and rollback from earlier versions, and provides manual verification and installation instructions for users who cannot use the transition release.
- If the key is lost, compromise is suspected or the signature scheme becomes unsafe, the maintainer stops signing, investigates the impact and announces the affected versions, status of the old key, new fingerprint and recovery steps through an independent channel. Never rely solely on a signature from a potentially compromised key to trust its replacement.

## Verification by version

For 0.2.x, follow the guide for your version, such as [Installing LaterStep 0.2.6](install-0.2.6.en.md).

## Versions 0.1.0 and 0.1.0-beta.1

The release signature covers the SHA-256 manifest for the maintainer’s source archive. GitHub’s automatic archives and locally built packages are outside its scope.

Save these four files in the same folder before verifying the signed source archive.

- `LaterStep.tar.gz`
- `SHA256SUMS`
- `SHA256SUMS.sig`
- `laterstep-release.pub`

Before unpacking, compare the key fingerprint with one obtained from the owner through an independent trusted channel. Stop if you cannot confirm the fingerprint or if either check fails.

```sh
ssh-keygen -lf laterstep-release.pub -E sha256
```

If the fingerprint matches, verify the signature and checksum in the same folder.

```sh
(
  set -eu
  signers=$(mktemp)
  trap 'rm -f "$signers"' EXIT
  awk 'NR == 1 && $1 == "ssh-ed25519" { print "NBE03xxx", $1, $2 }' laterstep-release.pub > "$signers"
  ssh-keygen -Y verify -f "$signers" -I NBE03xxx -n laterstep-release -s SHA256SUMS.sig < SHA256SUMS
  test "$(sha256sum LaterStep.tar.gz)" = "$(cat SHA256SUMS)"
  sha256sum --strict -c SHA256SUMS
)
```

## Ongoing fingerprint verification

When inviting testers, answering a request or changing keys, the maintainer shares the full SHA256 fingerprint and applicable versions through a trusted channel independent of GitHub. For a key change, identify the last releases covered by the old key, the first release using the new key and whether the old key remains trusted. If you cannot independently confirm the fingerprint or it differs, stop before unpacking or installing.
