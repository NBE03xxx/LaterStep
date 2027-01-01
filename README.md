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

Ubuntu 26.04 LTS（amd64）では、[0.4.2 の署名を確認し、deb またはソースからインストール](docs/install-0.4.2.md)します。ログイン画面（GDM）で自分の名前を選び、右下の歯車から **LaterStep** を選びます。

[Debian 13 で試す（試験サポート）](docs/install-debian.md)

## リモートアクセス

任意の追加パッケージで利用できる[デスクトップ共有](docs/remote-access.md)では、接続先で毎回許可を受けて、ログイン中の画面を見たり、開いているアプリの操作を手伝ったりできます。[0.4.3（未公開）](docs/notes-0.4.3.md)では、接続後にアプリも起動できます。0.5.0 以降は遠隔起動とリモートログインを目指します。

[MIT ライセンス](LICENSE) · [Smithay](third_party/Smithay-MIT.txt) · [リリースノート](docs/notes-0.4.2.md) · [変更履歴](CHANGELOG.md) · [画像の出典](docs/images/README.md) · [開発資料](docs/development.md)
