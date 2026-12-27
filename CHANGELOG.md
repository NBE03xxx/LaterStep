# 変更履歴 / Changelog

## [0.1.0-rc.1](docs/preview-notes.md)（正式版候補・未公開 / Unreleased candidate）

- 窓を閉じた後に残る描画面の記録を整理し、繰り返し起動したときのメモリ増加を抑えました。
- Prune expired output surface records to reduce memory growth when applications restart.
- XWayland の大きな窓で右上のボタンが画面外に出る問題と、通常サイズに戻しても最大化の表示が残る問題を修正しました。
- Keep controls accessible when placing large XWayland windows and clear stale maximization flags on restore.

- 設定の復元が完了直前に中断した場合にも、復元前の退避データを保持するよう修正。
- Preserve the original settings backup if recovery is interrupted just before completion.

- 日本語文書と画像の保存、アプリの反復起動、仮想環境でのスリープ復帰の試験を拡充。
- Expanded tests for saving Japanese documents and images, repeatedly launching applications and resuming virtual machines.

- [更新前の退避と復旧](docs/update.md)を追加し、ベータ、RC、正式版のローカルパッケージの更新順を修正。
- Added [backup and rollback](docs/update.md#english) and corrected local package ordering across beta, RC and stable versions.

- 不具合報告向けに `laterstep-check --report` を追加。環境の概要を端末に表示します。
- Added `laterstep-check --report` to print a local summary for bug reports.

## [0.1.0-beta.1](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0-beta.1)（2026-12-26）

初回ベータ版。Ubuntu 26.04（amd64）と GDM を対象に、ソースからローカルパッケージを作成します。

[リリースノート / Release notes](docs/beta-notes.md) · [署名の検証 / Verify the source](docs/signing.md)

### デスクトップ

- Window Maker の操作感を取り入れた Wayland デスクトップを Rust と Smithay で実装。GPU 描画と Pixman に対応。
- 共通の Dock、ワークスペースごとの Clip、実行中の窓のアイコンを配置。ピンをドラッグして個別設定と一緒に移動できる。
- Super キーで開くアプリ一覧、背景の右クリックメニュー、コントロールセンターを統一。カテゴリと日本語検索からアプリを起動できる。
- ウィンドウの移動、サイズ変更、最大化、スナップ、デスクトップの表示と復元に対応。LaterStep のタイトルバーはボタン配置に合わせて中央揃え。
- 配色、背景、文字の拡大率、アイコン寸法、画面ごとの倍率、マウスとキーボード、自動起動を設定できる。

### アプリとシステム

- LaterStep のログイン時に専用の MATE 認証エージェントを起動し、管理者認証のダイアログを表示する。
- Wayland と XWayland のアプリ起動、IBus・Mozc の日本語入力、クリップボード共有、ファイルのドラッグに対応。
- 時計、音量、ネットワーク、電源、Bluetooth、入力モード、通知、システムトレイを Dock に表示。
- 画面共有の許可・停止、画面ロック、スリープ復帰と電源操作を統合。
- 日本語・英語の操作画面と手引き、GDM からの起動と導入確認用のローカルパッケージを用意。

[互換性](docs/compatibility.md) · [検証記録](docs/validation.md) · [配布前の確認事項](docs/release-plan.md)

### 操作と導入の改善

- Ptyxis から XWayland アプリへ日本語を貼り付ける際、コピー元が提供する UTF-8 を優先し、文字化けを防ぐ。
- 日英の検索付きオフラインヘルプを同梱し、設定画面で F1 を押すと該当する項目の説明が開く。
- Dock と Clip の両方に同じアプリがある場合は、移動先の登録を示し、両方の設定を保持する。
- 標準テーマで「配置」と「視覚効果」のアイコンが欠ける場合に代替を表示する。
- 日英の導入・操作ガイドに図を追加し、設定画面の画像9枚を更新。

### English

The first source beta targets Ubuntu 26.04 (amd64) with GDM. Build the session package locally from source.

- Launch apps with Super, search in Japanese or English, and pin apps to the shared Dock or a workspace’s Clip. Dragging a pin moves its settings with it. If the destination already has the app, both registrations are preserved.
- Snap and restore windows, adjust display and text scaling independently, and choose colors and backgrounds in Desktop Settings.
- Use IBus and Mozc with Wayland and XWayland apps. LaterStep prefers UTF-8 when you paste text from Ptyxis into XWayland apps.
- Manage volume, network connections and power from Control Center. LaterStep starts a dedicated MATE authentication agent when you sign in.
- Share your screen, lock the desktop and resume from sleep. See the [release notes](docs/beta-notes.md#before-testing) for precautions.
- Press F1 in settings to open the relevant topic in the searchable offline guide. Illustrated guides cover installation, everyday use and removal.
