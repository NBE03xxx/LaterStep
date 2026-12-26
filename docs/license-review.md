# 公開候補の依存関係と表示文書

Ubuntu 26.04 amd64 向けの 0.1.0-beta.1が対象。[初回点検](publication-audit.md)と[版ごとの一覧](cargo-audit.tsv)も参照。

## 配布範囲

- ソース候補には LaterStep の MIT 表示、Smithay の表示、補足資料、Cargo.lock を含める。Cargo の依存ソース一式とビルド済みバイナリは含めない。[画面例のクレジット](images/README.md)を画像とともに維持する。
- deb はローカル試験用とする。KMS の依存172件中5件は MIT 宣言を確認したが、固定版の表示文書を取得できていない。下の確認が済むまで deb の一般配布は保留する。全プラットフォームの依存275件ではこの5件を含む32件が要確認。
- 表示文書の有無は点検の一項目。MPL のソース同梱、プロトコルや生成物の表示、画像、署名は別途確認する。MIT の条件は [OSI の原文](https://opensource.org/license/mit) を参照。

## 上流との再照合

[Cargo の公開インデックス](https://index.crates.io/config.json)の各パッケージの最終掲載版、チェックサム、取り下げ状態を Cargo.lock と照合した。下記5件とも同じ版で、取り下げはなかった。各 crate の Cargo.toml.orig と .cargo_vcs_info.json を読み、対応する Git ツリーの全項目を確認した。いずれも独立した LICENSE、LICENCE、COPYING、NOTICE、COPYRIGHT は見つからなかった。

| 対象と固定版 | 再確認した上流 | 次に確認する内容 |
|---|---|---|
| [drm-fourcc 2.2.0](https://github.com/danielzfranklin/drm-fourcc-rs/tree/7b9f80060ffd4b35cd236437e65a17fb517d163c) | [後続の LICENSE](https://github.com/danielzfranklin/drm-fourcc-rs/blob/1ad1a978a9aaa78ff0016cc7013787e4d1d68682/LICENSE) は収録済みの補足と同一 | 2.2.0 に適用する著作権表示と許諾文を確認する。 |
| [libseat 0.2.4](https://github.com/PolyMeilex/libseat-rs/tree/00a7f14ae1cac8e475ec90bfdfb05884f53e1d0c) と [libseat-sys 0.2.0](https://github.com/PolyMeilex/libseat-rs/tree/cfc67eeb449b5a034a192a2fa8d23ca44d59832d) | [再確認時のツリー](https://github.com/PolyMeilex/libseat-rs/tree/1d2a9cc4e665b23d4209ba336d3e041bc77521cd) にも表示文書なし | Rust の2パッケージに共通の表示を使えるか、版ごとに確認する。 |
| [pixman 0.2.1](https://github.com/cmeissl/pixman-rs/tree/92f4f9c716d031d9c9c015ebe5fba49a771c5252) と [pixman-sys 0.1.0](https://github.com/cmeissl/pixman-rs/tree/ce00d51354470a0130e25b318d2cbabc19323a4e) | 調査時の先頭は pixman 0.2.1 のコミット | Rust バインディングの各版に対応する表示を確認する。 |

上流への問い合わせ文案は次のとおり。各リポジトリについて表のパッケージ名と版を入れる。問い合わせは未送信。

> We are preparing a Linux binary distribution that uses the Rust crates listed below. Their manifests specify MIT. Could you point us to the copyright and permission notices applicable to these exact versions, or confirm which later notice covers them?

回答を得たら、適用版、出典、原文を記録する。作者欄や OS のライブラリから著作権表示を推定しない。表示の揃った互換版に更新する場合もビルドと動作を再確認する。

## 再検査

```sh
cargo fetch --locked
mkdir -p target
python3 packaging/notices.py --audit >target/cargo-audit.tsv
diff -u docs/cargo-audit.tsv target/cargo-audit.tsv
python3 packaging/notices.py --require-reviewed >target/kms-notices.txt
```

最後のコマンドは未解決の依存を列挙して非ゼロで終了する。終了値を必ず確認する。全対象を点検する場合は `--audit --require-reviewed` を使う。ローカル試験用 deb は従来どおり REVIEW 表示を残して作成できる。

## 第18段階の判定

非公開候補 `2c814cc` の初回配布対象を **ソースのみ** とする。Git の追跡対象に含まれるコード、テスト、ビルド手順、文書・図、Cargo.lock、LICENSE、third_party を一緒に保つ。開発用の履歴、内部指針、ローカル deb、取得した依存ソース一式、ビルド結果、試験ログを含めない。一般公開の実施は別途承認を待つ。

- crates.io のインデックスで上記5件のチェックサムが Cargo.lock と一致し、取り下げなし。いずれも最終掲載版が固定版と同じで、新しい版への更新では解消できない。上記3件の再確認時の上流ツリーを再取得し、drm-fourcc の後続 LICENSE だけが見つかった。固定版への適用は推定しない。問い合わせは未送信。
- 全275件の再生成結果は [保存済み一覧](cargo-audit.tsv) と一致。KMS 版の厳格な検査は172件中5件の資料不足で終了値1。試験用 deb の表示資料に option-ext の Cargo.toml.orig と Rust ソース2件の本文を照合した。Wayland XML、Plasma、ANGLE の生成物に関する判断は継続する。deb と実行ファイルの一般配布は見送る。
- [画面例](images/README.md)の外部アイコンの帰属・変更内容とライセンスへのリンクを保持する。案内図2点は独自の SVG。画像単体の再利用時も出典を参照する。[初回監査](publication-audit.md)の12枚と README 用4枚を区別する。

参照先は [MIT](https://opensource.org/license/mit)、[MPL 2.0 FAQ](https://www.mozilla.org/en-US/MPL/2.0/FAQ/)、[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。この判定は試験公開するファイルの選定であり、依存を再配布する全条件の確認完了を意味しない。

## ローカル試験版の管理者認証

Ubuntu 26.04 の [mate-polkit](https://packages.ubuntu.com/resolute/mate-polkit)（調査版 1.26.1-6、[上流](https://github.com/mate-desktop/mate-polkit)）を利用する。Ubuntu の copyright に実行ファイルの主要ソースは LGPL-2+ と記載されている。ローカル用 deb には原パッケージの表示、入手版と参照元を残す。Git のソース候補にバイナリは含めない。deb の一般配布は、従来の検討事項に加えて当該版の対応ソースの提供方法も点検するまで保留する。

## 第35段階　正式版の配布判定

2026年12月26日の開発版では、**0.1.0 の配布候補を署名付きソースに限定する**。ローカルで deb を作る手順は維持する。ビルド済みの deb、単体の実行ファイル、依存ソース一式は一般配布に含めない。これは現在の配布範囲の判断で、正式版の公開承認は第36段階で別に行う。

### 固定依存と生成コード

- `packaging/notices.py --audit` の出力は全275件で保存済み一覧と一致し、要確認は32件。KMS の厳格検査は172件中、上表の5件について表示資料が不足し、終了値1。各版のチェックサムは公開インデックスと一致し、取り下げなし。いずれも後続版は見つからなかった。3リポジトリの先頭は上表の再確認時と同じ。drm-fourcc の後続 LICENSE を含め、適用する表示を推定しない。[MIT の原文](https://opensource.org/license/mit)に照らして、固定版に対応する著作権表示と許諾文を確認してから再判定する。
- KMS 構成で Smithay 0.7.0 → winit 0.30.13 → wayland-protocols-plasma 0.3.12 の経路を確認した。winit が使う blur の [XML](https://docs.rs/crate/wayland-protocols-plasma/0.3.12/source/plasma-wayland-protocols/src/protocols/blur.xml) は LGPL-2.1-or-later。クレート全体の MIT 表記だけでは扱わない。表示資料に XML の著作権・許諾表示を確認した。Wayland の各生成物の範囲と対応ソースの提供方法は、バイナリ配布時に判断する。
- KMS 構成の gl_generator 0.14.0 は Smithay のビルド依存。khronos_api 3.1.0 の ANGLE 用 XML 2件には別の LICENSE への参照がある。[生成器](https://docs.rs/crate/gl_generator/0.14.0/source/registry/mod.rs)は GL_ANGLE_ または EGL_ANGLE_ で始まる拡張を要求した場合に該当 XML を読み込む。[Smithay のビルド定義](https://docs.rs/crate/smithay/0.7.0/source/build.rs)には両指定がなかった。この結果は他のレジストリや生成物の配布条件を確定するものではない。

### 認証エージェント

[Ubuntu 26.04 の mate-polkit](https://packages.ubuntu.com/resolute/mate-polkit) 1.26.1-6 amd64 の deb は APT の SHA-256 と一致した。ローカル試験用 deb に入れた専用エージェントと表示文書は、Ubuntu パッケージのものとバイト単位で一致した。主要ソースの表示は LGPL-2+。

[Ubuntu の配布元](https://archive.ubuntu.com/ubuntu/pool/universe/m/mate-polkit/)で次の3点を取得した。後者2点の長さと SHA-256 は dsc と一致し、debian/copyright はバイナリ側の表示と一致した。今回は dsc の署名確認やソースからの再ビルドは行っていない。

- [mate-polkit_1.26.1-6.dsc](https://archive.ubuntu.com/ubuntu/pool/universe/m/mate-polkit/mate-polkit_1.26.1-6.dsc)
- [mate-polkit_1.26.1.orig.tar.xz](https://archive.ubuntu.com/ubuntu/pool/universe/m/mate-polkit/mate-polkit_1.26.1.orig.tar.xz)
- [mate-polkit_1.26.1-6.debian.tar.xz](https://archive.ubuntu.com/ubuntu/pool/universe/m/mate-polkit/mate-polkit_1.26.1-6.debian.tar.xz)

将来 deb を公開する場合は、そのビルドで取得した版を基準に、認証済みのソース索引または署名で出所を確認し、対応ソースと表示を同じ配布先で維持する方法を整える。版の変更時は再確認する。今回はソースの所在と内容の一部を照合した段階で、配布先への掲載は行っていない。
