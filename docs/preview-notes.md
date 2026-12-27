# LaterStep 0.1.0 リリースノート / Release notes

[English](#english) · [変更履歴 / Changelog](../CHANGELOG.md)

2026年12月27日に [LaterStep 0.1.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0) を初の正式版として公開しました。

## 日本語

Ubuntu 26.04 LTS（amd64）と GDM を対象に、署名付きソースを配布しています。[導入手順](gdm.md)に沿って手元でパッケージを作成してください。

### 初回ベータ版からの変更

- アプリを繰り返し開閉したときのメモリ増加を抑えました。
- XWayland の大きな窓を開いたときに右上のボタンを操作しやすくし、通常サイズに戻した後も最大化の表示が残る問題を修正しました。
- **更新前の退避**。現在のパッケージと設定を一緒に保存し、必要なときに旧版に戻せます。本体だけ戻すか、設定も戻すかを選べます。
- **設定の復元**。復元の最後で処理が中断しても、再試行で元の設定の退避データを上書きしないようにしました。
- **環境の診断**。`laterstep-check --report` で不具合報告用の概要を確認できます。自動送信はありません。共有する前に内容をご確認ください。

### 更新の前に

1. 旧版の `target` にある deb とチェックサムを残し、新しいソースは別の場所に展開します。旧版のファイルがない場合は、この手順で旧版に戻せません。
2. [署名](signing.md)を確認し、[導入手順](gdm.md)に沿ってビルドします。更新時はインストール前に [退避と復旧](update.md) を読み、LaterStep からログアウトして Ubuntu で退避します。
3. 退避対象に文書、背景画像の実体、画面モード、ピンの個別コマンドは含まれません。必要なファイルは別途保存してください。

一部の仮想マシンではスリープからの復帰に問題があります。ロック画面が見えない場合はパスワードを入力しないでください。外部モニターとタッチパッドの実機確認は保留中です。[既知の問題](known-issues.md)と[対応環境](compatibility.md)もご覧ください。

## English

[LaterStep 0.1.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0) was released on December 27, 2026. This is the first stable release. Follow the [installation guide](gdm.en.md) to build a local package from the signed source archive for Ubuntu 26.04 LTS (amd64) with GDM.

### Changes since the first beta

- Reduced memory growth when repeatedly opening and closing applications.
- Improved initial placement of large XWayland windows and fixed the maximized indicator remaining on after restoring a window.
- **Rollback**. Save the installed package and settings before updating. You can reinstall the previous package and decide separately whether to restore settings.
- **Recovery**. Retrying an interrupted restore now preserves the original settings backup, even if the interruption happened just before completion.
- **Diagnostics**. Run `laterstep-check --report` to review a local summary for bug reports. Nothing is sent automatically. Review the output before sharing.

### Before updating

1. Keep the old deb and checksum in the original `target` directory. Extract the new source elsewhere. You need both old files to roll back.
2. [Verify the signature](signing.md) and [build the package](gdm.en.md). Before installing the update, sign out of LaterStep and [prepare the backup](update.md#english) in Ubuntu.
3. Save documents, wallpaper files, display modes and custom pin commands separately. They are outside the settings backup.

Some virtual machines have trouble resuming from suspend. Do not enter a password unless the lock screen is visible. Physical external monitors and touchpads still need testing. See [known issues](known-issues.md#english).

[不具合の報告 / Report a bug](https://github.com/NBE03xxx/LaterStep/issues/new/choose) · [脆弱性の非公開報告 / Report a vulnerability privately](../SECURITY.md)
