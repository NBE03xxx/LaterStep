# Verifying older source releases

[日本語](signing.md)

For 0.2.0, use the [six-file verification procedure](install-0.2.0.en.md).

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
