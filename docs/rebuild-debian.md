# Debian 13 amd64 での再構築試験

[English](rebuild-debian.en.md) · [Debian 13 で試す](install-debian.md)

試験サポート用の手順です。テスト用の署名を正式配布物の署名として扱わないでください。出所を確認した試験セットを使います。ホストへのインストールは不要です。

## 準備

Debian 13 の試験 VM で trixie、trixie-security、trixie-updates、trixie-backports を有効にします。対象のコンパイラーと主要パッケージの版は展開後の BUILD-TOOLS.txt で照合します。

実行ファイルを比較する場合は、BUILD-TOOLS.txt の `x11-dl` 欄も確認してください。`pkg-config --variable=libdir xi` などの結果を、標準パス（`standard`、`/usr/lib/x86_64-linux-gnu`）、その他のパス（`other`）、取得不可（`unavailable`）に分けています。任意の開発パッケージの有無で生成コードが変わるため、比較には検出条件をそろえた新しい作業ディレクトリを使います。

```bash
sudo apt-get update
sudo apt-get install -t trixie-backports --no-install-recommends rustc cargo
sudo apt-get install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl-dev libgles-dev libglib2.0-dev libcairo2-dev libpango1.0-dev \
  libgdk-pixbuf-2.0-dev libseat-dev libinput-dev libudev-dev libpixman-1-dev \
  libgbm-dev libdrm-dev dpkg-dev desktop-file-utils python3 gzip openssh-client fakeroot
```

今回の構築環境に合わせる場合は、次の開発パッケージも追加します。

```bash
sudo apt-get install libxi-dev libxcursor-dev libxinerama-dev libxrandr-dev libxtst-dev
```

## 本体の再構築

確認済みの LaterStep-rebuild.tar.xz を空の作業ディレクトリに置き、一般ユーザーで実行します。準備後はネットワーク接続なしで本体を作れます。

```bash
tar -xf LaterStep-rebuild.tar.xz
cd LaterStep
export CARGO_HOME="$PWD/.rebuild-cargo" CARGO_NET_OFFLINE=true
bash scripts/build-session.sh --binary-only
```

成果物は target/release/laterstep です。[依存ソースと除外範囲](rebuild.md#収録範囲)は Ubuntu 版と共通です。[XML の変更と再リンク](rebuild.md#xml-を変更する)も同じ手順で行えます。元のアーカイブを保存し、変更は作業コピーで行ってください。

## 認証エージェント

独立した MATE 認証エージェントの対応ソースは同じセットの dsc、orig.tar.xz、debian.tar.xz です。別の作業ディレクトリに3点を置き、trixie の deb-src を有効にして次を実行します。ビルド依存の準備にはネットワークが必要です。

```bash
sudo apt-get update
sudo apt-get build-dep mate-polkit=1.26.1-4
dpkg-source -x mate-polkit_1.26.1-4.dsc source
cd source
dpkg-buildpackage -b -us -uc
```

同梱品は Debian の公式バイナリ 1.26.1-4+b1 です。ビルド環境によって出力は異なります。再ビルドしたパッケージのインストールは不要です。

[権利表示](../packaging/mate-polkit-notice.txt) · [MATE の許諾全文](../third_party/mate-polkit-LGPL-2.txt) · [Plasma の許諾全文](../third_party/LGPL-2.1.txt)
