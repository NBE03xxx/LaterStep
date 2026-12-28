# 更新前の退避と旧版への復旧

[English](#english) · [導入と削除](gdm.md) · [設定の復元対象](session.md#設定の退避と復元)

この手順は 0.1.0 以降の `scripts/session-update.py` を使用します。公開済みの beta.1 にこのスクリプトはありません。新旧両方のソースを別々の場所に展開してください。**同じ場所で再ビルドすると旧版の deb が上書きされます。**

## 更新前

0.2.0 の配布用 deb を使う場合、下記の新版ビルドに代えて[6点の確認](install-0.2.0.md)を行い、そのフォルダーで以下を実行してください。以降は展開した LaterStep フォルダー内で進めます。旧版の退避は同じです。

For the 0.2.0 distribution deb, [verify all six files](install-0.2.0.md#english) first. Run the following in that directory instead of building the new package. Continue from the extracted LaterStep directory and keep your old package.

```bash
(
  set -eu
  test ! -e LaterStep
  tar -xf LaterStep.tar.gz
  mkdir LaterStep/target
  cp laterstep-session_0.2.0_amd64.deb LaterStep/target/laterstep-session.deb
  cd LaterStep/target
  sha256sum laterstep-session.deb >laterstep-session.deb.sha256
)
```

1. 導入時に自分で作った旧版の `target` を保存します。`laterstep-session.deb` と `laterstep-session.deb.sha256` の両方が必要です。例では旧版のソースを `~/LaterStep-old` とします。旧版がなければ、この手順では元のパッケージに戻せません。
2. ソースから作る場合は[署名を確認](install-0.2.0.md)し、別の場所で[ビルド](gdm.md#020-をソースからビルドする)まで進め、インストール前にここへ戻ります。以降は新版のソースの最上位で操作します。保存先には自分だけが使う新しいディレクトリを指定してください。取得元の分からない deb や設定を使わないでください。
3. 作業と設定を保存し、復元予約が残っていないことを確認します。LaterStep からログアウトし、同じユーザーで Ubuntu にログインします。設定を使う各ユーザーで退避し、パッケージの更新は PC ごとに1回行います。

```bash
python3 -I scripts/session-update.py prepare "$HOME/LaterStep-old/target" target "$HOME/LaterStep-rollback"
```

「更新準備完了」が表示されたら次へ進みます。失敗したら更新せず原因を確認してください。退避先が既にある場合は別の名前を指定し、復旧時にも同じ名前を使います。

旧版の deb とチェックサム、設定8ファイル分の `settings.json` を保管します。Dock・Clip の登録と配置、外観、ワークスペース、入力などが対象です。個別コマンドを含む pin-options.ini、画面モード、壁紙画像や文書は退避しません。更新・削除でこれらを消す処理はありません。退避先には個人設定が含まれるため公開しないでください。

## 更新と確認

```bash
(cd target && sha256sum -c laterstep-session.deb.sha256) &&
  sudo apt install ./target/laterstep-session.deb &&
  laterstep-check
```

APT の変更対象を確認し、意図しない削除があれば中止します。正常ならログイン画面で LaterStep を選び、Dock、Clip、ワークスペース、外観、日本語入力を確認します。通常の更新では設定の復元操作は不要です。

## 更新に失敗したら

Ubuntu に戻って `dpkg-query -W laterstep-session` と `laterstep-check` で現在の版と状態を確認します。旧版が正常ならそのまま使えます。APT が未完了を報告する場合は `sudo dpkg --audit` で確認し、問題が解消するまで次の更新を重ねないでください。

### 旧版に戻す

LaterStep からログアウトし、Ubuntu で保存済みの旧版を確認してから実行します。設定を戻さず、本体だけで復旧できる場合はここまでです。

```bash
(cd "$HOME/LaterStep-rollback" && sha256sum -c laterstep-session.deb.sha256) &&
  sudo apt install --allow-downgrades "$HOME/LaterStep-rollback/laterstep-session.deb" &&
  laterstep-check
```

### 設定も戻す場合だけ

次のコマンドは**次回の LaterStep ログイン時に対象設定を置き換えます**。更新後の変更を残したい場合は実行しないでください。旧版に戻した後、新版ソースの最上位から一般ユーザーで実行します。

```bash
python3 -I scripts/session-update.py restore "$HOME/LaterStep-rollback" --confirm
```

復元直前の設定は別に退避されます。取り消すには復元後に「デスクトップ設定」→「セッション」→「復元前の設定に戻す」で確認し、再ログインします。旧版でも起動できない場合は Ubuntu に戻り、[登録の解除](gdm.md#登録の解除)を参照してください。

## English

Use the commands above in order from the newer source tree. The helper is included from 0.1.0 onward. Keep the original locally built deb and its checksum in a separate directory (here, `~/LaterStep-old/target`) before building a new package. For a local build, [verify the files](install-0.2.0.md#english), [build the deb](gdm.en.md#build-020-from-source) in a separate directory and return here before installing it.

Save your work, finish or cancel pending restores, sign out of LaterStep and sign into Ubuntu as the same user. Run **prepare** without sudo. Choose a fresh private destination. It saves the previous package and eight settings files, including pin layout, appearance, workspaces and input. Per-pin commands, display modes, image files and documents are excluded. Back up each user's settings separately. Only proceed if preparation succeeds.

Run the second block once per machine. Review APT's proposed changes before accepting. Check the new session after login. If the old version is still installed and healthy after an error, no downgrade is needed. If necessary, return to Ubuntu and run the third block to reinstall the trusted previous package. Resolve any incomplete APT transaction first.

Only run the final **restore** command if you also want to replace settings at the next LaterStep login. It requires the saved package version to be installed. Use the Session page to return to the pre-restore settings if needed. Keep the private backup until you have verified the result.
