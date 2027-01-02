# LaterStep 本体の再構築と再リンク

[English](rebuild.en.md)

[0.4.6 の導入案内](install-0.4.6.md) · [0.4.7 の導入案内（未公開）](install-0.4.7.md)

0.4.0〜0.4.7 のキットでは `libeis-dev libei-dev freerdp3-dev libwinpr3-dev` も準備します。build.rs、src/eis.c、preview/rdp.c、preview/server.py を同梱します。下記の展開と CARGO_HOME の設定後に `bash scripts/build-rdp-package.sh --candidate` を実行すると、Ubuntu 用の両 deb を target に作成します。パッケージ化には Ubuntu の mate-polkit の deb も必要です。オフラインでは MATE_DEB に絶対パスを指定します。追加側は OS のライブラリを使い、FreeRDP の NOTICE と Apache-2.0 を同梱します。

[Debian 13 の再構築試験](rebuild-debian.md)

Ubuntu 26.04 amd64 向けの再構築資料です。対象は deb 内の `/usr/libexec/laterstep/laterstep` です。MATE 認証エージェントは独立した実行ファイルで、対応ソースは別添です。対象の版（[0.2.0](install-0.2.0.md)、[0.2.1](install-0.2.1.md)、[0.2.2](install-0.2.2.md)、[0.2.3](install-0.2.3.md)、[0.2.4](install-0.2.4.md)、[0.2.5](install-0.2.5.md)、[0.2.6](install-0.2.6.md)、[0.2.7](install-0.2.7.md)、[0.2.8](install-0.2.8.md)、[0.2.9](install-0.2.9.md)、[0.2.10](install-0.2.10.md)、[0.3.0](install-0.3.0.md)、[0.3.1](install-0.3.1.md)、[0.3.2](install-0.3.2.md)、[0.3.3](install-0.3.3.md)、[0.3.4](install-0.3.4.md)、[0.4.0](install-0.4.0.md)、[0.4.1](install-0.4.1.md)、[0.4.2](install-0.4.2.md)、[0.4.3](install-0.4.3.md)、[0.4.4](install-0.4.4.md)、[0.4.5](install-0.4.5.md)、[0.4.6](install-0.4.6.md)）の署名を検証してください。

## 準備

配布元と署名を確認したセットだけを使用します。[導入手順](gdm.md#開発パッケージの準備)の Rust、Cargo と開発パッケージを用意します。使用した版は BUILD-TOOLS.txt にあります。再構築にはシステム側のコンパイラー、開発ライブラリと Python 3.12 以降が必要です。作業用に空のフォルダーを使い、一般ユーザーで実行します。

```bash
tar -xf LaterStep-rebuild.tar.xz
cd LaterStep
export CARGO_HOME="$PWD/.rebuild-cargo"
bash scripts/build-session.sh --binary-only
```

成果物は `target/release/laterstep` です。既存のログイン環境にはインストールしません。ソースは src、固定版の入力は Cargo.lock、依存ソースは registry、生成器は wayland-scanner、呼び出し元は wayland-protocols-plasma にあります。

## 収録範囲

[依存一覧](rebuild-audit.tsv)の172件のうち166件は registry に原本を収録しました。6件は reduced に配置し、[除外一覧](../packaging/rebuild-exclude.txt)のテスト用データ、画像、WebGL 拡張定義など77件を省いています。残したファイルの内容は変更していません。ANGLE の XML には[上流の許諾文](../third_party/ANGLE-BSD.txt)が適用されます。元の固定版は Cargo.lock.upstream で確認できます。この資料は LaterStep の KMS 本体用です。

## XML を変更する

次のコマンドは作業コピーに一度だけ実行します。元のアーカイブを照合し、Plasma だけを編集できるローカル依存に変更します。表示されたパスの XML を編集してください。変更を再配布する場合は変更内容と日付を明示し、元の表示を残してください。

```bash
python3 scripts/edit-plasma.py
```

編集後は毎回、以下を実行します。XML だけの変更も生成器に読ませるため、Plasma のビルド結果を消してから再リンクします。

```bash
cargo clean --frozen --release -p wayland-protocols-plasma
bash scripts/build-session.sh --binary-only
```

[利用条件と権利表示](../packaging/plasma-notice.txt) · [LGPL 2.1](../third_party/LGPL-2.1.txt) · [MIT](../LICENSE)
