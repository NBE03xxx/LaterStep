# 変更履歴 / Changelog

## 0.2.0（未公開 / Unreleased）

[リリースノート / Release notes](docs/notes-0.2.0.md) · [配布物の検証 / Verification](docs/install-0.2.0.md)

### 0.1.0 からの変更

- インストールしたアプリを一覧に反映し、F5 で再読み込みできるようにしました。
- Dock と Clip のピンを1対1で交換し、直前の配置変更を取り消せます。同じアプリの窓をまとめて順に復元・切り替えできます。
- クラシックメニュー、カスタム配色、壁紙からの配色候補、縦3列の窓配置を追加しました。
- 時計、日めくり、タイマー、CPU メーター、スポイトと外部 DockApp 用の API を追加しました。
- Ubuntu 26.04 amd64 用の deb、再構築資料、認証エージェントの対応ソースを署名対象に加えました。

### Changes since 0.1.0

- Refresh installed applications automatically or press F5.
- Swap pins, undo the last move or swap, and optionally group, restore and cycle through windows.
- Choose a classic menu, custom colors or a palette derived from the wallpaper. Snap windows into three columns.
- Added a clock, calendar, timer, CPU meter, color picker and an external DockApp API.
- Expanded the signature manifest to cover the Ubuntu 26.04 amd64 deb, rebuild kit and corresponding authentication agent sources.

## [0.1.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0)（2026-12-27）

[リリースノート / Release notes](docs/preview-notes.md) · [署名の検証 / Verify the source](docs/signing.md)

### 初回ベータ版からの変更

- アプリを繰り返し開閉したときのメモリ増加を抑えました。
- XWayland の大きな窓を開いたときに操作ボタンが画面外に出る問題と、元のサイズに戻した後も最大化の表示が残る問題を修正しました。
- [更新前の退避と旧版への復旧](docs/update.md)に対応しました。設定の復元が中断しても、復元前の退避データを保持します。
- ローカルパッケージをベータ版、RC、正式版の順に更新できるよう、版番号の付け方を修正しました。
- `laterstep-check --report` で不具合報告用の概要を端末に表示できます。自動送信はありません。
- 日本語文書と画像の保存、アプリの反復起動、仮想環境でのスリープ復帰の試験を拡充しました。

### Changes since the first beta

- Reduced memory growth when repeatedly opening and closing applications.
- Improved initial placement of large XWayland windows to keep controls on screen and fixed stale maximization indicators after restoring a window.
- Added [backup and rollback](docs/update.md#english). An interrupted settings restore now preserves the original backup.
- Corrected local package version ordering so upgrades proceed from beta to RC to stable.
- Added `laterstep-check --report` to print a local summary for bug reports. Nothing is sent automatically.
- Expanded tests for saving Japanese documents and images, repeatedly launching applications and resuming virtual machines.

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
