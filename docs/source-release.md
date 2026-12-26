# 公開候補の準備

2026年12月26日に [0.1.0-beta.1](beta-notes.md) を Ubuntu 26.04 amd64 向けに公開した。[初回の事前判定](beta-review.md)と[公開後の運用](beta-operations.md)を区別する。新しい変更は[変更履歴](../CHANGELOG.md)の Unreleased に記載し、公開済みのタグと署名済みアーカイブは維持する。

## 手元でソース候補を作る

開発用リポジトリのルートで実行する。Python 3.12 以降と Git を使う。作業ツリーに変更がある場合は停止する。

```sh
bash scripts/check-source.sh
python3 scripts/prepare-source.py
```

表示された新しいディレクトリに次の3点ができる。再実行すると別のディレクトリを作る。

- `LaterStep.tar.gz` は現在の Git ツリーから取り出したソース。内部指針、開発履歴、ビルド成果物は除く。
- `SHA256SUMS` はこのアーカイブのチェックサム。候補ディレクトリで `sha256sum -c SHA256SUMS` を実行する。[署名手順](signing.md)に従い、配布専用の OpenSSH Ed25519 鍵で一覧に署名する。
- `LaterStep/` は同じ内容の新規 Git リポジトリ。main にファイルをステージした状態で、コミット、タグ、リモートはない。開発用のリポジトリには変更を加えない。

候補の LaterStep ディレクトリで一覧、差分、画像、連絡先、ログの例、ライセンスを人が確認する。生成処理は機密情報全般の検査を代替しない。変更が必要なら開発側で修正して作り直す。

```sh
git ls-files
git diff --cached --stat
git remote -v
bash scripts/check-source.sh
```

## 公開前の判断

1. [依存関係の再点検](license-review.md)と[画像・履歴の確認](publication-audit.md)を行う。ソースと deb の判定を分ける。deb の試験版を公開物に添付しない。
2. [検証結果](validation.md)、日英 README、導入と削除の説明、[貢献手順](../CONTRIBUTING.md)、[セキュリティ報告先](../SECURITY.md)を照合する。
3. 公開用の作者名とメールアドレスを決め、候補リポジトリだけに設定する。初回コミット前に Git の既定の個人情報が使われないことを確認する。開発履歴は移送しない。
4. 所有者の承認後、GitHub に空の非公開リポジトリを作成する。候補と接続してから、読み取り権限のみの [CI](../.github/workflows/check.yml) の結果を確認する。CI はソース試験、KMS ビルド、依存一覧の比較を行い、公開やパッケージのアップロードは行わない。
5. 一般公開の判断は別途行う。公開後は管理者が [GitHub の非公開報告を有効化](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository)し、報告ボタンと通知先を確認する。設定までの連絡は配布者が個別に受ける。
6. リリース時は版、変更履歴、対象環境、既知の問題を確定し、署名とチェックサムを検証する。

## 第23段階の運用手順

- リポジトリの説明とトピック、既定ブランチ main、Issues の有効化を確認する。転送前に [不具合](../.github/ISSUE_TEMPLATE/bug.md)、[機能提案](../.github/ISSUE_TEMPLATE/feature.md)、[変更提案](../.github/pull_request_template.md)の案内と SECURITY.md を照合する。非公開の段階では担当者への個別連絡を使う。
- 依存は Cargo.lock と Actions の固定 SHA で管理する。公開判定のたびに加え、月次と重要な勧告の受信時に RustSec、Cargo の更新候補、Actions の上流を確認する。影響する構成、修正版、表示資料の差を追う。依存変更は開発側で個別に行い、ソース試験、KMS ビルド、全依存一覧の比較、該当する操作の回帰試験を実行する。非公開候補の自動更新や自動マージは行わない。
- [日英のリリースノート](beta-notes.md)で対象環境、配布形式、既知の問題、通常の報告先と非公開の報告先を確認する。公開時に未公開表記を更新し、収録するコミットと日付を所有者が決定する。
- 公開の承認後、[非公開報告の設定](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository)を有効化する。報告ボタンの表示、管理者の通知設定、許可を得た協力者による機密情報を含まないテスト報告の受信と返信を確認する。確認が済むまで公開 Issue に詳細を投稿しないよう案内する。

### 非公開候補の確認記録

第23段階で GitHub の説明、Issues 有効、main のみ、タグなし、PRIVATE を確認した。トピックに desktop-environment、rust、smithay、ubuntu、wayland、wayland-compositor、window-maker を登録した。既存の不具合・変更提案のテンプレートを維持し、機能提案のひな形を開発側に追加した。GitHub の公開範囲や開発側の送信先は変更していない。

公開候補の `2c814cc` までの3コミットは公開用アカウントと noreply を使用。履歴検査で拾ったホームパスは隔離したパッケージ試験用、メール候補は Wayland のプロトコル試験用の文字列、代入候補は内部の登録識別子・ポータル・入力試験の変数だった。新しい転送の前にも同じ検査を繰り返す。
