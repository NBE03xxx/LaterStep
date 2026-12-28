# Ubuntu に LaterStep を追加する

Ubuntu 26.04（amd64）のログイン画面に **LaterStep** を追加します。いつもの Ubuntu もそのまま選べます。

## 導入

0.2.0 用の deb をお持ちの場合は[署名の確認と導入](install-0.2.0.md)へ進んでください。以下は 0.1.0 の手順です。

### 1. パッケージを作る

[v0.1.0 の配布ページ](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0)からソース一式と署名関連の3ファイルを入手し、[署名とチェックサムを確認](signing.md)してから展開します。手元で作成した deb とチェックサムがすでにある場合は、手順 2 に進めます。

Ubuntu の端末で `sudo apt update` を実行し、パッケージの一覧を更新します。Rust と Cargo が未導入なら `sudo apt install rustc cargo` で導入します。続いて、ビルドに使うパッケージをインストールします。

```bash
sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl1-mesa-dev libgles-dev libglib2.0-dev libcairo2-dev libpango1.0-dev \
  libgdk-pixbuf-2.0-dev libseat-dev libinput-dev libudev-dev libpixman-1-dev \
  libgbm-dev libdrm-dev dpkg-dev desktop-file-utils python3 gzip
```

ビルド中に Ubuntu の APT から管理者認証用の `mate-polkit` を取得します。インターネット接続と Ubuntu の標準のリポジトリ設定（universe を含む）が必要です。認証画面は LaterStep 専用に組み込まれます。MATE デスクトップを追加する必要はありません。

LaterStep のソースにある `Cargo.toml` と同じフォルダーで、次のコマンドを実行します。

```bash
bash scripts/build-session.sh
```

### 2. ファイルを確認してインストールする

同じ場所で次のコマンドを実行します。

```bash
(cd target && sha256sum -c laterstep-session.deb.sha256)
```

`laterstep-session.deb: OK` と表示されたら、インストールしてから導入状態を確認します。初回は日本語入力などに使う推奨パッケージも一緒に導入します。

```bash
sudo apt install ./target/laterstep-session.deb
laterstep-check
```

必須項目が「正常」と表示されたら、ログインの準備は完了です。任意項目は[使いたい機能に合わせて選べます](distribution.md#ubuntu-2604-への導入)。

### 3. ログイン画面で LaterStep を選ぶ

作業を保存して Ubuntu からログアウトします。ログアウトするとこのページも閉じるので、歯車の位置を図で確認しておきましょう。

![ログイン画面の操作図。自分の名前を選び、パスワードを入力する前に右下の歯車でLaterStepを選びます](images/gdm-login.ja.svg)

1. ログイン画面で自分の名前を選びます。
2. 右下の歯車をクリックして **LaterStep** を選びます。
3. ログイン画面にパスワードを入力してログインします。

初めてのログインで歯車や LaterStep が見つからないときは、Ubuntu に戻って `laterstep-check` を実行します。必須項目が正常なら、作業を保存して PC を再起動し、もう一度ログイン画面で自分の名前を選んでください。

## はじめてのデスクトップ

**Super** キーを押して離すと、アプリ一覧が開きます。検索欄をクリックするか `/` を押して、使いたいアプリの名前を入力します。

![Superキーでアプリ一覧を開いたLaterStep。左上にClip、右端にDockがあります](images/desktop.png)

右上のミキサーをクリックすると、音量や明るさを調整できます。背景を右クリックして「コントロールセンター」を選んでも開けます。

[ピン留めや窓の操作を見る](quickstart.ja.md) · [画面例の出典](images/README.md)

## Ubuntu に戻る

作業を保存し、コントロールセンターの「電源」→「ログアウト」を選びます。確認画面で「ログアウト」を押し、ログイン画面で自分の名前を選んで、歯車から **Ubuntu** を選びます。

## 更新する

再ビルド前に旧版の deb とチェックサムを別の場所に保存してください。[更新前の退避と旧版への復旧](update.md)で、設定も保管できます。

**LaterStep を更新する**ときは、新しいソースで導入手順 1 と 2 を繰り返し、ログインし直します。推奨パッケージを導入済みの場合は、手順 2 のインストールに次のコマンドも使えます。

```bash
sudo apt install --no-install-recommends ./target/laterstep-session.deb
```

### システム更新時の再起動

GNOME Software（「ソフトウェア」）から再起動の要求が届くと、LaterStep に確認画面が表示されます。作業を保存して「再起動」を選びます。あとで再起動する場合は「キャンセル」を選びます。

## 登録の解除

Ubuntu に戻り、端末で次のコマンドを実行します。

```bash
sudo apt remove laterstep-session
```

ログイン画面から LaterStep が消え、個人設定とログは残ります。

[旧版に戻す手順](distribution.md) · [GDM の仕組みと検証記録](gdm-validation.md)
