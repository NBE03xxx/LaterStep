# LaterStep

[English](README.en.md) · [使い方](docs/quickstart.ja.md) · [インストール](docs/gdm.md#導入)

LaterStep は、Window Maker の操作感を取り入れた軽量な Wayland デスクトップ環境です。Wayland アプリに加え、XWayland を通じて X11 アプリも使えます。Rust と Smithay で開発しています。

![左上に Clip、右端に Dock、中央にアプリケーションランチャーを開いた LaterStep](docs/images/desktop.png)

**Super** キーでアプリ一覧を開き、検索欄をクリックするか `/` を押すと、日本語で検索できます。

いつも使うアプリは右端の **Dock** にピン留め。特定の作業で使うアプリは、Dock から左上の **Clip** にドラッグすると、そのワークスペース専用になります。

背景を右クリックすると、ワークスペースを切り替えたり、コントロールセンターから配色やアイコンの配置を変えたりできます。

![ライトモードの右クリックメニュー](docs/images/system-menu.png)

背景を右クリックして **ヘルプ** を選ぶと、オフラインで使い方を読めます。デスクトップ設定では **F1** で表示中の項目の説明が開きます。

## はじめる

Ubuntu 26.04 LTS（amd64）では、[0.4.7 の署名を確認し、deb またはソースからインストール](docs/install-0.4.7.md)します。ログイン画面（GDM）で自分の名前を選び、右下の歯車から **LaterStep** を選びます。

[Debian 13 で試す（試験サポート）](docs/install-debian.md)

## リモートアクセス

Ubuntu 版では、**デスクトップ設定 → その他 → リモートアクセス** で[追加パッケージを管理](docs/update.md#リモートアクセスの管理)できます。導入後にログインし直し、[デスクトップ共有](docs/remote-access.md)で画質を選びます。「接続方法」を開き、接続元の PC で SSH 転送を開始してから、共有する PC で待受を開始します。接続先で毎回許可を受けて、ログイン中の画面を閲覧したり、アプリを起動・操作したりできます。遠隔起動とリモートログインは 0.5.0 以降の目標です。

[MIT ライセンス](LICENSE) · [Smithay](third_party/Smithay-MIT.txt) · [リリースノート](docs/notes-0.4.7.md) · [変更履歴](CHANGELOG.md) · [画像の出典](docs/images/README.md) · [開発資料](docs/development.md)
