# LaterStep 0.4.7 の導入

**未公開です。** 公開後に次の手順を使ってください。

作業を保存し、待受と共有を停止します。0.4.5 または 0.4.6 で `laterstep-rdp` を導入済みなら、「デスクトップ設定 → その他 → リモートアクセス」から[本体とまとめて更新](update.md)できます。0.4 系の本体だけをお使いの場合は「LaterStep について」から更新します。更新後はログインし直してください。

**0.4.0〜0.4.4 で追加パッケージを導入済みの場合**は、LaterStep からログアウトし、[Ubuntu から両方をまとめて更新](update.md#端末から操作する場合)してください。

[English](install-0.4.7.en.md) · [リリースノート](notes-0.4.7.md)

0.3 系から更新する場合は先に [0.3.4](install-0.3.4.md) に移り、[デスクトップ設定から更新](update.md)します。リモートアクセスは任意です。

Ubuntu 26.04 LTS（amd64）と GDM が対象です。通常はビルド済みの **deb** をお勧めします。どの方法でも、まず以下の検証を行います。

Debian 13 では[試験サポートの手順](install-debian.md)を使ってください。

## 署名とファイルの確認

[配布ページ](https://github.com/NBE03xxx/LaterStep/releases)で v0.4.7 の**Assets** から以下の10点を新しいフォルダーに保存します。自動生成されたソース2点は使いません。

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

同じフォルダーで以下を実行し、配布者から別経路で受け取った指紋全文と比較します。一致を確認できなければ、ここで中止します。

```bash
ssh-keygen -lf laterstep-release.pub -E sha256
```

一致したら署名と7点のハッシュを検証します。最後に PASS が出た場合だけ次へ進みます。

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

## インストール

更新する場合は[旧版の退避と更新](update.md)に進みます。初めて導入する場合は、次のどちらかを選んでください。

### deb からインストール（推奨）

検証したフォルダーで次を実行し、APT が表示する変更内容を確認します。

```bash
sudo apt install ./laterstep-session_0.4.7_amd64.deb && laterstep-check
```

必須項目が正常ならログアウトし、[ログイン画面で LaterStep を選びます](gdm.md#ログイン画面で-laterstep-を選ぶ)。

### ソースからインストール

[ビルド手順](gdm.md#ソースからビルドする)に沿って `LaterStep.tar.gz` を展開し、手元で作成した `target/laterstep-session.deb` をインストールします。

### 配布版の再構築（開発者向け）

配布版と同じ入力で本体を作るには、[再構築手順](rebuild.md)に沿って `LaterStep-rebuild.tar.xz` を使います。Plasma のぼかし通信規約と生成部分には LGPL 2.1 以降を適用します。[権利表示](../packaging/plasma-notice.txt)と[許諾全文](../third_party/LGPL-2.1.txt)を同梱しています。

## リモートアクセスを追加する

「デスクトップ共有」では、接続先であらかじめ LaterStep にログインし、接続のたびに許可します。リモートログインは 0.5.0 以降の開発目標です。

0.4.7 にログインして「デスクトップ設定 → その他 → リモートアクセス → インストール…」を選びます。現地で管理者認証を行い、再ログインしてください。待受は手動で開始します。依存パッケージが不足する場合は[端末での導入手順](update.md#端末から操作する場合)を参照してください。別途 SSH 接続が必要です。[Windows と Remmina の接続手順](remote-access.md)も参照してください。
