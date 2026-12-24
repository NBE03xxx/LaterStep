# 公開候補の準備

初回候補は Ubuntu 26.04 amd64 用の LaterStep 0.1.0。版番号、タグ、公開日は所有者が決める。[変更履歴](../CHANGELOG.md)の Unreleased は公開日の決定まで維持する。

## 手元でソース候補を作る

開発用リポジトリのルートで実行する。Python 3.12 以降と Git を使う。作業ツリーに変更がある場合は停止する。

```sh
bash scripts/check-source.sh
python3 scripts/prepare-source.py
```

表示された新しいディレクトリに次の3点ができる。再実行すると別のディレクトリを作る。

- `LaterStep.tar.gz` は現在の Git ツリーから取り出したソース。内部指針、開発履歴、ビルド成果物は除く。
- `SHA256SUMS` はこのアーカイブのチェックサム。候補ディレクトリで `sha256sum -c SHA256SUMS` を実行する。署名は別途行う。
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
