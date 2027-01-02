# Debian 13 で LaterStep を試す

[English](install-debian.en.md) · [再構築手順](rebuild-debian.md)

**Debian 13（amd64）・GDM 向けの試験サポートです。** GNOME に戻れる仮想マシンを用意し、作業前にスナップショットを取ってください。物理 GPU、スリープ・復帰、周辺機器の実機検証は保留中です。

Debian 版の本格開発は、Ubuntu 版のリモートログインの開発・安定化が完了してから進めます。正式サポートの開始時期は未定です。

ここでは自分でビルドした Debian 用 deb を使います。Ubuntu 用の公開 deb とオンライン更新は使いません。各手順でエラーが出たら、次に進む前に原因を確認してください。

## 1. 準備とビルド

[開発パッケージの準備](rebuild-debian.md#準備)を済ませます。信頼できる開発ソースで、ビルドスクリプトが `--debian13` に対応していることを確認し、ソースの先頭ディレクトリで実行します。依存ファイルと認証エージェントの取得には通信が必要です。

```bash
bash scripts/build-session.sh --debian13 &&
  bash scripts/test-session-package.sh
```

初回は次の保存先を使います。更新版をビルドしたときは、先頭の `old` だけを `new` に変更して、同じブロックを実行してください。既存の保存先は上書きしません。

```bash
dest="$HOME/LaterStep-old"
mkdir -m 700 "$dest" &&
  cp target/laterstep-session.deb target/laterstep-session.deb.sha256 "$dest/" &&
  (cd "$dest" && sha256sum -c laterstep-session.deb.sha256 &&
    dpkg-deb -f laterstep-session.deb Package Version Architecture X-LaterStep-Platform)
```

両方の版で `laterstep-session`、末尾が `+deb13` の版番号、`amd64`、`debian-13` を確認してください。チェックサムはコピーの確認用です。配布元の証明には使えません。

## 2. 初めて導入する

GNOME の端末で実行し、APT が提案する変更を確認します。旧版の deb とチェックサムは復旧のために残してください。

```bash
sudo apt-get --no-remove install "$HOME/LaterStep-old/laterstep-session.deb" &&
  sudo apt-get check && laterstep-check
```

ログアウトして GDM で利用者を選び、歯車から **LaterStep** を選んでログインします。元に戻るには、ログアウトして **GNOME** を選びます。選択肢が更新されない場合は作業を保存して試験 VM を再起動します。

## 3. 手動で更新する

手順1で新版を `LaterStep-new` に保存します。設定の復元予約があれば先に完了させます。LaterStep からログアウトし、同じ利用者で GNOME に入り、次を実行します。退避先は新しいフォルダー名を使います。

```bash
laterstep-update prepare "$HOME/LaterStep-old" "$HOME/LaterStep-new" "$HOME/LaterStep-rollback" &&
  sudo apt-get --no-remove install "$HOME/LaterStep-new/laterstep-session.deb" &&
  sudo apt-get check && laterstep-check
```

退避先には旧版の deb、チェックサム、設定8ファイル分の記録が入ります。個別コマンドや壁紙画像などは別途保存してください。LaterStep に入り直し、設定と動作を確認します。次の更新では現在の版を旧版に指定し、保存先と退避先を新しくしてください。

## 4. 旧版と設定を戻す

同じ利用者で GNOME に戻ります。退避した旧版を先に導入し、版番号を確認します。APT の確認では LaterStep を意図した版に戻すことを確認してください。

```bash
(cd "$HOME/LaterStep-rollback" && sha256sum -c laterstep-session.deb.sha256) &&
  sudo apt-get --no-remove --allow-downgrades install "$HOME/LaterStep-rollback/laterstep-session.deb" &&
  sudo apt-get check && laterstep-check
```

更新前の設定に戻すときだけ、一般ユーザーで次を実行します。

```bash
laterstep-update restore "$HOME/LaterStep-rollback" --confirm
```

次回の LaterStep ログインで復元されます。復元直前の設定は通常 `~/.config/laterstep/before-restore.json` に残ります。GDM が入力を受け付けない場合はパスワードの再入力を控え、作業を保存して試験 VM を再起動してください。

## 5. 削除する

GNOME に戻って実行します。個人設定と退避先は残ります。

```bash
sudo apt-get remove laterstep-session && sudo apt-get check
```
