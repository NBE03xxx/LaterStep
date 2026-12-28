# LaterStep 0.2.0 の導入 / Installing LaterStep 0.2.0

[English](#english) · [リリースノート](notes-0.2.0.md)

Ubuntu 26.04 LTS（amd64）と GDM が対象です。通常はビルド済みの **deb** をお勧めします。どの方法でも、まず以下の検証を行います。

## English

For Ubuntu 26.04 LTS (amd64) with GDM, we recommend the **prebuilt deb**. Verify the files below before choosing an installation method.

## 署名とファイルの確認 / Verification

[GitHub Releases](https://github.com/NBE03xxx/LaterStep/releases) で **LaterStep 0.2.0** の Assets を開き、以下の9点を新しいフォルダーに保存します。0.2.0 が見つからない場合は、別の版のファイルを使わずにお待ちください。GitHub の自動生成アーカイブは使いません。

Save these nine files from **LaterStep 0.2.0 → Assets** on [GitHub Releases](https://github.com/NBE03xxx/LaterStep/releases) in a new directory. If 0.2.0 is missing, wait until it appears. Do not substitute GitHub's automatic source archives.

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

更新する場合は[旧版の退避と更新](update.md)に進みます。初めて導入する場合は、次のどちらかを選んでください。

### deb からインストール（推奨）

検証したフォルダーで次を実行し、APT が表示する変更内容を確認します。

```bash
sudo apt install ./laterstep-session_0.2.0_amd64.deb && laterstep-check
```

必須項目が正常ならログアウトし、[ログイン画面で LaterStep を選びます](gdm.md#ログイン画面で-laterstep-を選ぶ)。

### ソースからインストール

[0.2.0 のビルド手順](gdm.md#020-をソースからビルドする)に沿って `LaterStep.tar.gz` を展開し、手元で作成した `target/laterstep-session.deb` をインストールします。

### 配布版の再構築（開発者向け）

配布版と同じ入力で本体を作るには、[再構築手順](rebuild.md)に沿って `LaterStep-rebuild.tar.xz` を使います。Plasma のぼかし通信規約と生成部分には LGPL 2.1 以降を適用します。[権利表示](../packaging/plasma-notice.txt)と[許諾全文](../third_party/LGPL-2.1.txt)を同梱しています。

## Installation

For upgrades, follow the [backup and update instructions](update.md#english). For a new installation, choose one of the two methods below.

### Install the prebuilt deb (recommended)

In the verified directory, run the following command and review the changes proposed by APT.

```bash
sudo apt install ./laterstep-session_0.2.0_amd64.deb && laterstep-check
```

Once all required checks pass, sign out and [choose LaterStep at sign-in](gdm.en.md#choose-laterstep-at-sign-in).

### Install from source

Follow the [0.2.0 build instructions](gdm.en.md#build-020-from-source) to extract `LaterStep.tar.gz` and install your locally built `target/laterstep-session.deb`.

### Rebuild the distributed executable (developers)

Use `LaterStep-rebuild.tar.xz` and the [rebuild instructions](rebuild.md) to reproduce the executable with the distribution build inputs. The Plasma blur protocol and its bindings are covered by LGPL 2.1 or later. See the [notice](../packaging/plasma-notice.txt) and [license](../third_party/LGPL-2.1.txt).
