# LaterStep 0.1.0-beta.1 リリースノート / Release notes

[2026-12-26 公開 / Released](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0-beta.1) · [既知の問題 / Known issues](known-issues.md) · [ソースの署名と検証 / Verify the source](signing.md)

## 日本語

LaterStep は Window Maker の操作感を取り入れた Wayland デスクトップです。最初のベータ版では Ubuntu 26.04（amd64）と GDM を対象に、ソースから手元でパッケージを作成して導入します。ビルドにはインターネット接続と Ubuntu の universe リポジトリが必要です。

- **Super** でアプリを検索し、よく使うアプリを Dock やワークスペースごとの Clip に登録できます。
- コントロールセンターから音量や電源を操作し、デスクトップ設定から配色や配置、文字の大きさを変更できます。
- 管理者権限が必要なときは、LaterStep 専用の認証画面が開きます。
- 日本語と英語の表示、IBus・Mozc、Wayland と XWayland のアプリ、画面共有と画面ロックに対応します。

背景を右クリックして **ヘルプ** を選ぶと、オフラインで使い方を読めます。デスクトップ設定では **F1** で表示中の項目の説明が開きます。

[導入と削除](gdm.md) · [基本操作](quickstart.ja.md) · [変更履歴](../CHANGELOG.md)

### 試す前に

- 作業を保存し、ログイン画面から Ubuntu に戻れる状態で試してください。仮想環境ではスリープ復帰後に表示が戻らない場合があります。ロック画面を確認できないときはパスワードを入力しないでください。
- 外部モニターとタッチパッドの実機確認は保留中です。Firefox の GPU 動画再生支援は試験構成で確認しています。
- 画面共有は信頼できる環境で、機密情報を閉じてから試してください。ワークスペースを切り替えても画面全体の共有は続きます。
- 通常の不具合は再現手順と環境を添えて報告してください。脆弱性は[非公開の報告手順](../SECURITY.md)に従ってください。

## English

LaterStep is a Wayland desktop inspired by Window Maker. The first beta targets Ubuntu 26.04 (amd64) with GDM. Build the session package locally from source. You’ll need an internet connection and the Ubuntu universe repository.

- Press **Super** to find apps. Pin them to the Dock or to a workspace's Clip.
- Use Control Center for volume and power. Adjust colors, layout and text size in Desktop Settings.
- LaterStep provides its own authentication dialog for tasks that require administrator privileges.
- Try the English or Japanese interface, IBus and Mozc, Wayland and XWayland apps, screen sharing and screen locking.

Right-click the desktop and choose **Help** to read the offline guide. In Desktop Settings, press **F1** for help with the current page.

[Install or remove](gdm.en.md) · [Quick start](quickstart.en.md) · [Changelog](../CHANGELOG.md)

### Before testing

- Save your work and keep the Ubuntu session available. Some virtual machines lose video output after suspend. Only type your password when you can see the lock screen.
- Physical external monitors and touchpads still need testing. Firefox GPU video decoding has been tested in an experimental configuration.
- Test screen sharing in a trusted environment. Close private information first. Sharing continues across workspace changes.
- Include your setup and steps when reporting a bug. Follow the [private reporting procedure](../SECURITY.md) for security issues.
