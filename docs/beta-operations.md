# ベータ版の運用 / Beta support

[既知の問題 / Known issues](known-issues.md) · [貢献手順 / Contributing](../CONTRIBUTING.md) · [脆弱性の非公開報告 / Security](../SECURITY.md)

## 不具合を報告する

1. [既存の報告](https://github.com/NBE03xxx/LaterStep/issues)を検索します。脆弱性や認証・ロックの回避に関する詳細は公開せず、非公開報告を使います。
2. [不具合または機能提案](https://github.com/NBE03xxx/LaterStep/issues/new/choose)を選びます。不具合には版、関連アプリ、画面倍率、直接ログインかウィンドウ内か、頻度、再現手順と期待・実際の結果を添えます。
3. 公開中の beta.1 は手書きで構いません。開発版の診断機能は次のコマンドで試せます。管理者権限は不要です。

開発用のソースの最上位で実行する場合

```sh
python3 -I packaging/laterstep-check --report
```

診断機能を含む版のインストール後

```sh
laterstep-check --report
```

端末には Ubuntu の版、導入済みパッケージのアーキテクチャ、実行端末のセッション種別、LaterStep と関連するパッケージの版を表示します。起動中の版や実際のアプリの描画方式とは異なる場合があります。ローカルビルド日時は省略します。判定不能は unknown、未検出は unavailable です。LaterStep の未検出またはパッケージ照会失敗時は終了値1です。

ファイル保存、クリップボード操作、外部送信はしません。必要な行だけを確認して貼り付けてください。ユーザー名、ファイル名、通知、入力内容、接続先、認証情報を含むログや画面全体は投稿しないでください。

## English

Check [known issues](known-issues.md#english) and existing issues, then choose [a bug report or feature request](https://github.com/NBE03xxx/LaterStep/issues/new/choose). Report security concerns [privately](../SECURITY.md). Include the version, app, display scale, direct or nested session, frequency, steps, expected and actual results.

For beta.1, describe your setup manually. For development builds, use the first command above in the development source tree or the second after installation. The report shows Ubuntu, architecture, session type and selected installed package versions. It does not identify the running compositor or save, copy or upload the report. Review and share only the relevant lines. Remove private data from screenshots and logs.

## 報告を受けたとき

- 認証回避、情報漏えい、データ消失、ログイン不能を優先します。脆弱性を公開 Issue に転記しません。通常の報告では影響する版、再現性、回避策を確認し、修正に再現テストを付けます。
- 管理者は [GitHub の通知手順](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository)に沿って、対象リポジトリの Watch で All Activity または Custom の Security alerts を確認します。メールで受け取る場合は[個人設定](https://github.com/settings/notifications)の Subscriptions → Watching → Notify me で Email を確認します。通常の Issue も受け取る場合は Issues を購読対象に含めます。
- 報告入口の表示、個人の購読設定、実際の通知到達は別々に確認します。実在の報告を受けたら到達を確認し、報告者や非公開の内容を公開記録に含めません。

## 修正版を準備するとき

1. 公開タグと対象コミットを記録します。beta.1 の修正は必要に応じて 0.1.0-beta.2、機能固定後は 0.1.0-rc.1、正式版は 0.1.0 を候補とします。正式版の互換性を保つ修正は 0.1.1 などのパッチ版にします。既存タグや署名済み配布物は上書きしません。
2. 変更を [Unreleased](../CHANGELOG.md) にまとめます。候補を決めたら Cargo.toml と Cargo.lock の自パッケージの版、日英の説明、既知の問題、手引きを照合します。ローカル deb の版は `dpkg --compare-versions` で直前の配布版から更新できることを確認します。
3. [開発計画](release-plan.md#正式版に向けた計画)に従い、再現試験、回帰試験、異なる版からの更新と設定保持、新規導入、復旧を確認します。配布範囲を再点検し、[公開候補](source-release.md)を開発履歴から分離します。
4. 所有者の承認に従い GitHub の候補コミットと CI を照合します。[署名](signing.md)、別環境の検証、タグ、下書きと添付、内容確認、公開の順に進めます。各操作の承認範囲を守り、候補を変えたときは再検証・再署名します。
5. 公開後は匿名で取得した4点を原本と照合し、署名、新規導入と起動を確認します。後続の main に実際の公開日とリリースへのリンクを記載します。重大な問題が分かった場合は影響範囲と復旧案を所有者に報告し、公開停止や修正版の判断を求めます。
