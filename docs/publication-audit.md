# 第11段階　公開候補の点検記録

2026年12月20日。Ubuntu 26.04 amd64、Cargo.lock と kms 構成を対象とした。ソース公開候補とローカル deb の点検結果であり、再配布の承認ではない。計画と次の試験は[第11〜17段階](release-plan.md)を参照。

## 1　使用版に表示文書がない5件

各 crate の Cargo.toml.orig は MIT を指定している。配布されたソースの著作権表示、.cargo_vcs_info.json の SHA、[原典一覧](../third_party/cargo/sources.txt)を照合した。GitHub の当該コミットの再帰ツリーは全件取得でき、独立した LICENSE、COPYING、NOTICE は見つからなかった。crate の作者欄から著作権者や年を推定しない。

| crate | 使用版の原典 | 対応 |
|---|---|---|
| drm-fourcc 2.2.0 | [7b9f800](https://github.com/danielzfranklin/drm-fourcc-rs/tree/7b9f80060ffd4b35cd236437e65a17fb517d163c) | 後述の参考資料を追加 |
| libseat 0.2.4 | [00a7f14](https://github.com/PolyMeilex/libseat-rs/tree/00a7f14ae1cac8e475ec90bfdfb05884f53e1d0c) | 使用版の表示を上流に確認する候補 |
| libseat-sys 0.2.0 | [cfc67ee](https://github.com/PolyMeilex/libseat-rs/tree/cfc67eeb449b5a034a192a2fa8d23ca44d59832d/libseat-sys) | libseat と一緒に確認 |
| pixman 0.2.1 | [92f4f9c](https://github.com/cmeissl/pixman-rs/tree/92f4f9c716d031d9c9c015ebe5fba49a771c5252/pixman) | 使用版の表示を上流に確認する候補 |
| pixman-sys 0.1.0 | [ce00d51](https://github.com/cmeissl/pixman-rs/tree/ce00d51354470a0130e25b318d2cbabc19323a4e/pixman-sys) | pixman と一緒に確認 |

drm-fourcc の [LICENSE 追加](https://github.com/danielzfranklin/drm-fourcc-rs/blob/bb1b81f184650e1418e1dce512e34071675206d7/LICENSE) は使用版から12コミット後。ソースにも変更があり、文書には個別の著作権者名がない。[上流の原文](../third_party/cargo/drm-fourcc-later.txt)を補足として収録し、5件すべてに REVIEW を残した。libseat-rs と pixman-rs の調査時の既定ブランチ直下にも独立した文書はなかった。Rust のバインディングと OS 側の同名ライブラリを混同しない。

配布判断には、上流が使用版に指定する表示、表示が明確な互換版への更新、または既存の記載で足りる根拠を記録する。外部への問い合わせは行っていない。

## 2　依存関係と deb

[全件一覧](cargo-audit.tsv)は LaterStep 自身を除く275件。各行の版、ライセンス式、直下の表示文書または補足、取得済み crate の SHA-256 を照合した。kms は Linux x86_64 のビルド時依存を含む172件で、実行ファイルに全件が組み込まれるという意味ではない。167件に表示資料があり、上記5件は未解決。other はその構成外の103件で、27件に直下の表示資料がない。別 OS 対応やソース一括同梱を始める際に再確認する。REVIEW は資料の不足を表し、行にファイル名があっても利用条件の確認完了を意味しない。

- LaterStep の [MIT](../LICENSE) と [Smithay の表示](../third_party/Smithay-MIT.txt)を維持。後者は Smithay 0.7.0 の LICENSE.txt と一致した。依存ごとの条件は別に扱う。[MIT 原文](https://opensource.org/license/mit)と [Apache 2.0 第4条](https://www.apache.org/licenses/LICENSE-2.0#redistribution)を参照。
- OR は利用する条件を選び、AND は両方を確認する。dpi は Apache と MIT、encoding_rs は選択した条件に加え BSD、unicode-ident は Unicode の表示を含む。target-lexicon の LLVM 例外、libloading の ISC も原文を収録する。ライセンス式を一律に MIT に置き換えない。
- [MPL 2.0 第3条](https://www.mozilla.org/en-US/MPL/2.0/#distribution)の確認対象は option-ext 0.2.0。deb の dependencies.txt.gz に同版の Cargo.toml.orig と src 以下の Rust ソース2件を原文で収録し、先頭で案内する。
- tracing-core の spin、Wayland の COPYING・XML の権利表示、Plasma の LICENSES、Khronos レジストリのコメントも収録する。wayland-protocols-plasma 0.3.12 の crate は MIT だがプロトコルごとに LGPL 等の別表記がある。生成コードへの適用範囲と配布条件、ANGLE の参照先、ビルド時に生成されたコードの表示は deb 公開前に確認する。ライセンス文書の抽出だけでこれらを判定しない。
- OS 提供の共有ライブラリ、外部コマンド、フォント、テーマは [導入時の依存](integration.md)として区別し、deb に実体を同梱しない。配布形態を変える場合は再点検する。

リポジトリのルートで実行する。全件確認時だけ他 OS の crate も Cargo の標準キャッシュに必要。未取得の場合は先に cargo fetch --locked を行う。通常のローカルビルドは従来どおりホスト用だけでよい。

```sh
python3 packaging/notices.py --audit > target/cargo-audit.tsv
diff -u docs/cargo-audit.tsv target/cargo-audit.tsv
python3 packaging/notices.py > target/dependencies.txt
grep ' REVIEW$' target/dependencies.txt
```

[パッケージ試験](distribution.md)では展開した資料を再生成結果と比較する。更新時に上流の版と原典、補足資料の対応、入れ子の文書や生成コード、表示資料内の意図しないローカル情報も再確認する。

## 3　素材

初回点検時の画像は docs の PNG 12枚。画像の内容、追加履歴、描画処理を確認した。当時の12枚に PNG のテキスト・Exif チャンクは検出されなかった。

| 対象 | 出典と判断 |
|---|---|
| clip.png、control-center.png | [独自の描画処理](../src/hardware.rs)の紙クリップとミキサー。変更 4147d5e。[参照した動作とデザイン](icons.md)を記録。 |
| button-palettes.png | LaterStep のボタンと配色の見本。追加 1bf7796。[窓の操作ボタン](window-buttons.md)を参照。 |
| preferences.png と preferences-*.png の計9枚 | 第24段階で全9枚を再撮影。[テーマ・書体・アイコンの出典](images/README.md)を参照。 |

単独の外部アプリアイコン、フォント、壁紙ファイルの同梱は見つからなかった。画面写真の全要素を独自の MIT 素材とはみなさない。公開用の撮影は架空の設定とデータに限る。

設定画面は一時ホームで試験用の初期値を渡し、仮想画面で GTK の各ページを表示して撮影した。全18項目のアイコンを照合し、Yaru で欠落した「配置」「視覚効果」は元の名前とシンボリック版がない場合に代替を使う。読み込んだアイコン19ファイルはリンク先も Yaru 内。Ubuntu の各パッケージの copyright と照合した。9枚の PNG は IHDR、IDAT、IEND のみ。個人の画面やアプリ一覧の写り込みは見当たらなかった。旧版は既存の非公開履歴にも含まれ、新版への差し替えだけでは過去の画像は消えない。

### 旧画像の扱い

非公開 GitHub の初回コミット `b8b3f89` から `2c814cc` まで、旧設定画面9枚は同じ内容だった。画面に見える機器名、配色、テーマ、入力例とトレイを目視点検し、個人の文書・利用者情報・秘密情報の写り込みや PNG のテキスト・Exif は見つからなかった。現行の画像とは別に、旧版の画面資料として既存の履歴を維持する。初回ベータのソースアーカイブには再撮影版だけを含める。

旧画像に表示された Yaru のテーマ名は、当時の全素材の版や出典を特定する証拠にはならない。旧画像を個別に転載したり、配布物に戻したりする場合は再点検する。新たに掲載上の問題が分かった場合は、一般公開を止め、所有者と対応を決める。

## 4　ソースと履歴

変更前の 50d27ca までの全ローカル参照を点検した。115コミット、現行211個と過去のみ1,017個の異なるファイル内容を対象とした。再実行は `python3 scripts/review-history.py`。一致内容を表示せず集計する。

- 作者・コミッターのメールが履歴に残る。内部向け開発指針には LAN の接続先があり、旧版にも含まれる。公開用の履歴なしスナップショットでは .gitattributes の export-ignore により内部指針を除く。通常の clone や push では除かれない。
- ホームパスはパッケージ試験用の架空の利用者。代入候補は登録トークン、テストの要素参照、環境変数名、ポータル名だった。調査対象の秘密鍵ヘッダー、代表的なトークン形式、認証情報入り URL は検出されなかった。過去の Clip 画像1枚に作成・更新日時があった。
- 検査は既知の形式と目視に限る。未追跡ファイル、到達不能な履歴、サーバーだけにある参照、未知の形式、画像に写り込んだ文字の自動判定は対象外。公開直前に候補を展開して確認し、公開用の作者名と連絡先を所有者が決める。元の履歴を書き換えたり、既存の main をそのまま外部に送ったりしない。

```sh
mkdir -p target
git archive --format=tar --prefix=LaterStep/ HEAD > target/source-review.tar
tar -tf target/source-review.tar
```

## 5　公開文書の構成

[日本語](../README.md)と[英語](../README.en.md)の README は、デスクトップの特徴、画像、基本操作、導入とライセンスへの入口に絞る。詳しい操作と復旧は[日本語](quickstart.ja.md)・[英語](quickstart.en.md)の手引き、設計は[開発方針](development.md)、試験範囲と結果は[検証記録](validation.md)から参照する。[変更履歴](../CHANGELOG.md)、[非公開の報告先](../SECURITY.md)、[貢献手順](../CONTRIBUTING.md)をリポジトリのルートに置く。

追加の画面例4枚は[画像の出典](images/README.md)に撮影条件と素材の表示を記載した。日英のアプリ一覧と背景メニューに個人のウィンドウやファイルは写していない。追加した PNG のチャンクは IHDR、IDAT、IEND のみで、テキストと Exif は含まれない。

## 6　次の判定

[ライセンスの再照合](license-review.md)と[履歴を含まないソース候補の作成手順](source-release.md)を追加した。署名や非公開報告機能の運用確認は公開手順に含める。

[第11〜17段階の計画](release-plan.md)に従い、新規 OS 試験はローカルで進められる。ソース公開には履歴の範囲、画像の更新、連絡先と公開文書の確認が残る。deb 配布には上記の表示と生成物の確認、署名・配布元の検証も必要。どちらも所有者の公開判断を待つ。
