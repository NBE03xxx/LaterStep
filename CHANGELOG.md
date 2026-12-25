# 変更履歴 / Changelog

## 0.1.0-beta.1（未公開 / Unreleased）

初回ベータ版。Ubuntu 26.04（amd64）と GDM を対象に、ソースからローカルパッケージを作成します。

[リリースノート / Release notes](docs/beta-notes.md) · [署名の検証 / Verify the source](docs/signing.md)

### デスクトップ

- Window Maker の操作感を取り入れた Wayland デスクトップを Rust と Smithay で実装。GPU 描画と Pixman に対応。
- 共通の Dock、ワークスペースごとの Clip、実行中の窓のアイコンを配置。ピンをドラッグして個別設定と一緒に移動できる。
- Super キーで開くアプリ一覧、背景の右クリックメニュー、コントロールセンターを統一。カテゴリと日本語検索からアプリを起動できる。
- ウィンドウの移動、サイズ変更、最大化、スナップ、デスクトップの表示と復元に対応。LaterStep のタイトルバーはボタン配置に合わせて中央揃え。
- 配色、背景、文字倍率、アイコン寸法、画面ごとの倍率、マウスとキーボード、自動起動を設定できる。

### アプリとシステム

- LaterStep のログイン時に専用の MATE 認証エージェントを起動し、管理者認証のダイアログを表示する。
- Wayland と XWayland のアプリ起動、IBus・Mozc の日本語入力、クリップボード共有、ファイルのドラッグに対応。
- 時計、音量、ネットワーク、電源、Bluetooth、入力モード、通知、システムトレイを Dock に表示。
- 画面共有の許可・停止、画面ロック、スリープ復帰と電源操作を統合。
- 日本語・英語の操作画面と手引き、GDM からの起動と導入確認用のローカルパッケージを用意。

[互換性](docs/compatibility.md) · [検証記録](docs/validation.md) · [配布前の確認事項](docs/release-plan.md)

### 操作と導入の改善

- Ptyxis から XWayland アプリへ日本語を貼り付ける際、コピー元が提供する UTF-8 を優先し、文字化けを防ぐ。
- 日英の検索付きオフラインヘルプを同梱し、設定画面の F1 から各項目の説明を開けるようにしました。
- Dock と Clip の両方に同じアプリがある場合は、移動先の登録を示し、両方の設定を保持する。
- 標準テーマで「配置」と「視覚効果」のアイコンが欠ける場合に代替を表示する。
- 日英の導入・操作ガイドに図を追加し、設定画面の画像9枚を更新した。

### English

LaterStep prefers UTF-8 when pasting text from Ptyxis into XWayland applications.

LaterStep starts its own MATE authentication agent for administrative prompts during a LaterStep login.

Search the offline guide in English or Japanese. Press F1 in settings to open the relevant topic.

The first source beta targets Ubuntu 26.04 (amd64) and GDM. It includes a Wayland compositor, XWayland support, a shared Dock, workspace Clips, app search, Japanese input, screen locking and screen sharing. Moving a pin preserves existing registrations on both sides when the destination already contains the app. Desktop Settings uses fallback icons for layout and effects. Illustrated guides cover installation, everyday use and removal.
