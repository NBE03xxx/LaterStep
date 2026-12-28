# LaterStep 本体の再構築と再リンク / Rebuilding and relinking LaterStep

Ubuntu 26.04 amd64 向けの再構築資料です。対象は deb 内の `/usr/libexec/laterstep/laterstep` です。MATE 認証エージェントは独立した実行ファイルで、対応ソースは別添です。[配布元の署名を検証](install-0.2.0.md)してください。

This kit rebuilds the LaterStep executable for Ubuntu 26.04 amd64. The independent MATE authentication agent has separate source files. Verify the [distribution signature](install-0.2.0.md#english) first.

## 準備 / Preparation

配布元と署名を確認したセットだけを使用します。[導入手順](gdm.md#開発パッケージの準備)の Rust、Cargo と開発パッケージを用意します。使用した版は BUILD-TOOLS.txt にあります。再構築にはシステム側のコンパイラー、開発ライブラリと Python 3.12 以降が必要です。作業用に空のフォルダーを使い、一般ユーザーで実行します。

Verify the bundle and its signature first. Install Rust, Cargo and the [Ubuntu development dependencies](gdm.en.md#build-dependencies). See BUILD-TOOLS.txt for the toolchain used. Use Python 3.12 or newer. Run in a clean directory as an ordinary user. No registry access is needed after installing the prerequisites.

```bash
tar -xf LaterStep-rebuild.tar.xz
cd LaterStep
export CARGO_HOME="$PWD/.rebuild-cargo"
bash scripts/build-session.sh --binary-only
```

成果物は `target/release/laterstep` です。既存のログイン環境にはインストールしません。ソースは src、固定版の入力は Cargo.lock、依存ソースは registry、生成器は wayland-scanner、呼び出し元は wayland-protocols-plasma にあります。

The output is `target/release/laterstep`. Nothing is installed. The registry directory contains the locked Rust sources for this platform, including wayland-scanner and wayland-protocols-plasma.

## 収録範囲 / Included sources

[依存一覧](rebuild-audit.tsv)の172件のうち166件は registry に原本を収録しました。6件は reduced に配置し、[除外一覧](../packaging/rebuild-exclude.txt)のテスト用データ、画像、WebGL 拡張定義など77件を省いています。残したファイルの内容は変更していません。ANGLE の XML には[上流の許諾文](../third_party/ANGLE-BSD.txt)が適用されます。元の固定版は Cargo.lock.upstream で確認できます。この資料は LaterStep の KMS 本体用です。

Of the 172 dependencies, 166 archives are intact. Six local overrides in reduced omit 77 test assets, images and WebGL extension files. Retained files are byte-for-byte originals. See the inventory, exclusions and ANGLE license above. Cargo.lock.upstream records original checksums. Use the included Cargo.lock and .cargo/config.toml together for this KMS build.

## XML を変更する / Editing the protocol

次のコマンドは作業コピーに一度だけ実行します。元のアーカイブを照合し、Plasma だけを編集できるローカル依存に変更します。表示されたパスの XML を編集してください。変更を再配布する場合は変更内容と日付を明示し、元の表示を残してください。

Run once per fresh copy. This checks the original archive and switches only Plasma to a local path. Edit the XML at the printed path. Preserve the notices and mark modified files with the changes and date if redistributing them.

```bash
python3 scripts/edit-plasma.py
```

編集後は毎回、以下を実行します。XML だけの変更も生成器に読ませるため、Plasma のビルド結果を消してから再リンクします。

After each edit, rebuild the protocol crate to force the generator to read the XML, then relink.

```bash
cargo clean --frozen --release -p wayland-protocols-plasma
bash scripts/build-session.sh --binary-only
```

[利用条件と権利表示 / Terms and attribution](../packaging/plasma-notice.txt) · [LGPL 2.1](../third_party/LGPL-2.1.txt) · [MIT](../LICENSE)
