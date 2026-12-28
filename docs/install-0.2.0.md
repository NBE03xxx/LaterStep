# LaterStep 0.2.0 の導入 / Installing LaterStep 0.2.0

[English](#english) · [リリースノート](notes-0.2.0.md)

Ubuntu 26.04 LTS（amd64）用の配布候補です。公開前のためダウンロード先は掲載していません。更新の場合は旧版と設定を[退避](update.md)してください。

## 署名とファイルの確認 / Verification

新しいフォルダーに以下の9点をそろえます。GitHub の自動生成アーカイブは使いません。

Place these nine files in a new directory. Do not substitute GitHub's automatic source archives.

- `LaterStep.tar.gz`
- `laterstep-session_0.2.0_amd64.deb`
- `LaterStep-rebuild.tar.xz`
- `mate-polkit_1.26.1-6.dsc`
- `mate-polkit_1.26.1.orig.tar.xz`
- `mate-polkit_1.26.1-6.debian.tar.xz`
- `SHA256SUMS`, `SHA256SUMS.sig`, `laterstep-release.pub`

同じフォルダーで以下を実行し、配布者から別経路で受け取った指紋全文と比較します。一致を確認できなければ、ここで中止します。

Compare the complete fingerprint with the one obtained independently from the maintainer. Stop unless they match.

```bash
ssh-keygen -lf laterstep-release.pub -E sha256
```

一致したら署名と6点のハッシュを検証します。最後に PASS が出た場合だけ次へ進みます。

After matching the fingerprint, verify the signature and all six payloads. Proceed only if the last line says PASS.

```bash
(
  set -eu
  signers=$(mktemp)
  trap 'rm -f "$signers"' EXIT
  awk 'NR == 1 && $1 == "ssh-ed25519" { print "NBE03xxx", $1, $2 }' laterstep-release.pub > "$signers"
  ssh-keygen -Y verify -f "$signers" -I NBE03xxx -n laterstep-release -s SHA256SUMS.sig < SHA256SUMS
  sha256sum LaterStep.tar.gz laterstep-session_0.2.0_amd64.deb LaterStep-rebuild.tar.xz \
    mate-polkit_1.26.1-6.dsc mate-polkit_1.26.1.orig.tar.xz mate-polkit_1.26.1-6.debian.tar.xz | cmp - SHA256SUMS
  sha256sum --strict -c SHA256SUMS
  echo PASS
)
```

## インストール

初めて導入する場合は、検証したフォルダーで次を実行します。APT の変更内容を確認してから進めてください。

```bash
sudo apt install ./laterstep-session_0.2.0_amd64.deb && laterstep-check
```

ログアウトし、ログイン画面で自分の名前を選び、歯車から LaterStep を選びます。[Ubuntu に戻る方法](gdm.md#ubuntu-に戻る)も確認できます。

ソースから作る場合は検証済みの `LaterStep.tar.gz` を展開し、[ビルド手順](gdm.md#導入)の開発パッケージの準備から進めます。配布版と同じ入力から本体を作る場合は[再構築手順](rebuild.md)を参照してください。Plasma のぼかし通信規約と生成部分には LGPL 2.1 以降を適用します。[権利表示](../packaging/plasma-notice.txt)と[許諾全文](../third_party/LGPL-2.1.txt)を同梱しています。

## English

This candidate for Ubuntu 26.04 LTS (amd64) is not public yet. For upgrades, [back up your previous package and settings](update.md#english). Complete the fingerprint and signature checks above before extracting or installing anything.

For a new installation, run `sudo apt install ./laterstep-session_0.2.0_amd64.deb && laterstep-check` in the verified directory. Review APT's proposed changes. Sign out, select your account, then choose LaterStep from the gear menu. You can [return to Ubuntu](gdm.en.md#return-to-ubuntu) at sign-in.

To build locally, extract the verified LaterStep.tar.gz and follow the [build instructions](gdm.en.md#installation) starting with the development packages. The [rebuild kit](rebuild.md) supplies the distribution build inputs. The Plasma blur protocol and its bindings are covered by LGPL 2.1 or later. See the [notice](../packaging/plasma-notice.txt) and [license](../third_party/LGPL-2.1.txt).
