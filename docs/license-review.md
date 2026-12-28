# 公開候補の依存関係と表示文書

Ubuntu 26.04 amd64 向け。[第47段階の再調査](#第47段階の再調査)と[依存ソース最終点検](#第47段階の依存ソース最終点検)に最新の確認結果を記載した。以下は 0.1.0-beta.1 からの経緯。[初回点検](publication-audit.md)と[版ごとの一覧](cargo-audit.tsv)も参照。

## ベータ版の配布範囲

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

## 外部 DockApp の作例

[スポイト](../examples/dockapps/eyedropper/picker.py)、[スポイトの SVG](../examples/dockapps/eyedropper/pipette.svg)、[カウンター](../examples/dockapps/counter/main.rs)は LaterStep 用に作成し、本体と同じ MIT で提供する。Rust のビルド結果や利用者が別途登録したプログラムは含めない。スポイトはシステムの Cairo と Rsvg を使用する。

## 第47段階の再調査

2026年12月27日。5件は crates.io で固定版とチェックサムが一致し、取り下げなし。上流の独立した表示文書は引き続き固定版で未確認。今回はディストリビューションが同一のソースに付けた表示を補足として採用した。

| Rust 依存 | 配布元のソース版 | 採用した資料 |
|---|---|---|
| drm-fourcc | Ubuntu resolute 2.2.0-4 | [著作権表示と MIT 許諾文](../third_party/cargo/drm-fourcc.txt) |
| pixman | Ubuntu resolute 0.2.1-1 | [同資料](../third_party/cargo/pixman.txt) |
| pixman-sys | Ubuntu resolute 0.1.0-1 | [同資料](../third_party/cargo/pixman-sys.txt) |
| libseat | Debian sid 0.2.4-1 | [同資料](../third_party/cargo/libseat.txt) |
| libseat-sys | Debian sid 0.2.0-1 | [同資料](../third_party/cargo/libseat-sys.txt) |

[Ubuntu](https://archive.ubuntu.com/ubuntu/dists/resolute/InRelease) と [Debian](https://deb.debian.org/debian/dists/sid/InRelease) の InRelease の署名、Sources.xz の SHA-256、各 orig.tar.gz と Cargo.lock の SHA-256 の一致、debian.tar.xz の SHA-256 を確認した。各補足の先頭に出典とハッシュを記し、debian/copyright をそのまま収録した。Ubuntu の libseat-sys 0.1.9 は版違いのため使っていない。後続版の drm-fourcc の文書は引き続き参考資料とする。上流への問い合わせは行っていない。

再確認には各配布元の同じ時点の InRelease、Sources.xz、該当する debian.tar.xz と、信頼済みの鍵束を archive-keyring.gpg として別々のディレクトリに用意する。Debian の鍵束は Ubuntu の認証済み debian-archive-keyring から展開した。sid は更新されるため、版の変更時は索引を再確認する。

```bash
python3 packaging/check-supplements.py "$ubuntu_dir" "$debian_dir"
python3 packaging/notices.py --require-reviewed >/dev/null
python3 packaging/notices.py --audit | cmp - docs/cargo-audit.tsv
```

KMS 構成は172件中の資料不足が5件から0件になった。全275件のうち構成外の27件は引き続き要確認。これは表示資料の検査結果で、生成物を含むバイナリ全体の配布許可を確定するものではない。

### 生成物と対応ソース

- 開発版の KMS ビルドで、winit が参照する Plasma の blur.xml 由来の `org_kde_kwin_blur_manager_interface` を本体中に確認した。Wayland の XML のインターフェイス名に `_interface` を付けて本体中を検索し、該当した XML 22件（重複・試験用定義を含む）の copyright 本文と同梱表示の一致を確認した。文字列による照合だけでは実行ファイルに含まれるコードの範囲を確定できない。
- [blur.xml](https://docs.rs/crate/wayland-protocols-plasma/0.3.12/source/plasma-wayland-protocols/src/protocols/blur.xml) は LGPL-2.1-or-later。許諾文と出典を収録した。[LGPL 2.1](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.en.html) の適用範囲、生成部分の変更・再構築に必要なソースや手順、再リンクに必要な資料の有無を確定するまで本番配布を保留する。
- Smithay の build.rs は EGL と GLES2 を要求する。gl_generator の ANGLE 専用 XML の選択条件に当たる指定はなく、生成した egl_bindings.rs と gl_bindings.rs にも GL_ANGLE_、EGL_ANGLE_ の指定は見つからなかった。依存やビルド機能の変更時は再確認する。
- mate-polkit-bin は mate-polkit に依存し、後者は共通の自動起動登録を含む mate-polkit-common に依存する。ほかのデスクトップへの影響を避けるため専用配置を維持する。Ubuntu の同一の署名済み InRelease から Packages.xz と Sources.xz を検証した。1.26.1-6 の amd64 deb、専用エージェントと表示文書、対応ソース3点を照合した。deb と同じ場所に dsc、orig.tar.xz、debian.tar.xz を置き、4点を同じ署名対象にする方式を試した。署名の信頼元は Ubuntu の索引で、個々の dsc 署名の検査や再ビルドによる一致確認は含まない。

### Plasma の生成コードと再リンク

Ubuntu 26.04 amd64 の KMS ビルドについて、`cargo tree --locked --offline --features kms -e features -i wayland-protocols-plasma` と固定版のソースを照合した。Smithay 0.7.0 の backend_winit から winit 0.30.13 の Wayland 経路を通じて wayland-protocols-plasma 0.3.12 の client が有効になる。画面効果をオフにしても、本体にはぼかし要求の定義が残る。対象は KWin のぼかしアルゴリズムではなく、通信規約の定義とその Rust バインディングである。

- [blur.xml](https://docs.rs/crate/wayland-protocols-plasma/0.3.12/source/plasma-wayland-protocols/src/protocols/blur.xml) は Martin Gräßlin と Marco Martin の著作物で、LGPL-2.1-or-later の指定がある。クレート自体の MIT 表示とは区別する。[許諾全文](../third_party/LGPL-2.1.txt) は同梱の plasma-wayland-protocols/LICENSES/LGPL-2.1-or-later.txt をそのまま収録した。
- [マクロ](https://docs.rs/crate/wayland-protocols-plasma/0.3.12/source/src/protocol_macro.rs) が wayland-scanner 0.31.11 の [インターフェイス生成](https://docs.rs/crate/wayland-scanner/0.31.11/source/src/interfaces.rs)と[クライアント生成](https://docs.rs/crate/wayland-scanner/0.31.11/source/src/client_gen.rs)をコンパイル中に呼ぶ。名称・版・要求・引数から定義とメソッドを作り、説明文は文書化にも使う。独立した生成済み Rust ファイルはなく、XML の著作権欄をそのまま実行ファイルに表示する処理もない。編集する入力と生成器の両方を提供する。
- [LGPL 2.1](https://spdx.org/licenses/LGPL-2.1-only.html) 第0・5条に照らし、機能的な定義だけでどこまで保護対象の表現を引き継ぐかは断定しない。ヘッダーの例外を一律に適用せず、配布上は XML とそれに由来する生成部分を LGPL 2.1 以降として扱い、2.1 の条件に沿う。独自コードの MIT は維持する。これは配布準備の方針で、法的判断の確定ではない。
- 第1・2・4・6条に沿い、著作者、条件、無保証の規定を保持する。変更して配布する場合は変更ファイルに変更と日付を明示し、対象部分を同じ条件で提供する。deb の説明と copyright に使用を明記し、[日英の表示](../packaging/plasma-notice.txt)と許諾全文を同梱する。自己使用のための変更とそのデバッグ目的のリバースエンジニアリングを認める。実行時に著作権表示を設ける場合も同じ帰属と許諾文の場所を示す。
- 本体に組み込まれるため、第6条(a)の資料を用意し、ダウンロード配布では同条(d)に従い同じ場所から同等に取得できる形を採る。各版の deb と[再構築資料](rebuild.md)を対で保持し、配布ページにも使用と資料への導線を示す。OS が提供する開発環境を前提とする。配布候補ごとに必要なツールの過不足、同梱する依存ソース内の素材と許諾、別環境での再リンクを点検してから配布可否を判断する。

### 第47段階の依存ソース最終点検

2026年12月27日、固定した Ubuntu 26.04 amd64 KMS 用の[172件の一覧](rebuild-audit.tsv)を作成した。8,028ファイルについてアーカイブのハッシュ、パス、ファイル種別、権利表示、SPDX 識別子と個別素材を点検した。本文の検索だけで全著作物の出所を証明することはできない。今回の判断はこの構成と版に限る。

| 対象 | 配布時の扱い |
|---|---|
| MIT、ISC、BSD、Zlib、[Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) 等 | 上流の著作者・許諾文・免責・NOTICE、LLVM 例外を維持。選択式であっても同梱表示を削らず、AND 条件は併せて扱う。dpi は Apache と MIT の両方、encoding_rs は WHATWG の BSD、unicode-ident は Unicode の条件も維持する。 |
| [MPL 2.0](https://www.mozilla.org/en-US/MPL/2.0/) の option-ext | 元のクレートと許諾文を保持し、deb の表示資料にも該当ソースを含める。 |
| Wayland・Plasma | XML と下位の LICENSES、著作者表示を保持し、[再リンク方針](#plasma-の生成コードと再リンク)を適用する。 |
| ファイル内の個別表示 | cursor-icon と winit の W3C 表示、futures-channel のキュー、gbm-sys・input-sys のヘッダー、xkbcommon・xkeysym の表示を抽出して deb にも収録。原本の該当部分を変更しない。 |
| khronos_api 3.1.0 | [gl-rs の固定版](https://github.com/brendanzab/gl-rs/tree/f150967b1c44ae888e6676f93f639ebc82771bdc/khronos_api)から ANGLE の参照を特定。egl_angle_ext.xml と gl_angle_ext.xml が上流とバイト単位で一致した。[同版の LICENSE](https://github.com/google/angle/blob/7403dd2cd3764fe96660fe09892e764e9ae1dbca/LICENSE) の[全文](../third_party/ANGLE-BSD.txt)を再構築資料と deb の表示資料に収録した。 |

6件は[除外一覧](../packaging/rebuild-exclude.txt)に従って KMS に不要な77ファイルを省いた。これらがすべて再配布禁止という判断ではない。

- khronos_api の [WebGL 拡張定義](https://github.com/KhronosGroup/WebGL/tree/c987f075bfdca44119175c41f547d849c08983a3/extensions)55件は個別の許諾を特定できなかった。拡張一覧を生成する処理のため空のディレクトリを保持する。使用する EGL・GL 定義と許諾表示付きの WebGL IDL は維持した。
- winit の [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/legalcode.en) の図4件、winit と drm のサンプル PNG 各4件を省いた。上流の ATTRIBUTION.md は保持した。
- libloading の Windows テスト DLL 2件、sha2 の試験データ6件、unicode-ident の試験データ2件を省いた。依存側の試験やサンプル全体を実行する用途には上流の原本を使う。

**判断**　この範囲では新たな表示不足は見つからなかった。166件は原本を保持し、6件は必要なファイルの内容を保持したままローカル依存として扱う。上流版を示す Cargo.lock.upstream と実際に使う Cargo.lock を区別する。除外前の資料は配布に使わない。依存、対象環境、収録範囲を変えた場合は再点検する。法的見解の確定、公開の承認、本番署名は含まない。
