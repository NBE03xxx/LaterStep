# LaterStep の更新と旧版への復旧

[English](update.en.md) · [導入と削除](gdm.md) · [設定の復元対象](session.md#設定の退避と復元) · [Debian 13 で試す](install-debian.md)

[0.4.6 の導入案内](install-0.4.6.md)

作業を保存し、設定の復元予約を済ませてください。

## デスクトップ設定で更新する（0.2.4 以降）

**0.4.4 以前でリモートアクセスを導入済みの場合**は、LaterStep からログアウトし、[Ubuntu の端末で本体と追加パッケージを同時に更新](#端末から操作する場合)します。0.4.5 以降では「リモートアクセス」から両方をまとめて更新できます。

0.2.3 からの初回更新には次の端末手順を使います。0.2.9 までの設定画面で更新できるのは 0.2 系の正式版です。通信に失敗した場合は再接続後に手動で確認してください。自動確認でパッケージの取得や管理者認証は行いません。

「ログイン時に一度だけ更新を確認する」は初期状態でオンです。LaterStep にログインして約30秒後に GitHub へ接続します。変更はすぐに保存されます。オフでも「今すぐ確認」を使えます。

新しい正式版の通知をクリックするか、デスクトップ設定の「その他」→「LaterStep について」を開きます。「変更内容を見る」で内容を読み、作業を保存して「更新する…」を選びます。「取得して更新」を押すと署名の検証と退避が始まります。認証画面を確認してから認証してください。更新後にログインし直すと新しい版になります。認証時にキャンセルすると、作成済みの退避先はホームに残ります。

0.2.4〜0.2.7 では「デスクトップ」→「LaterStep について」を開きます。以下の整理機能は 0.2.8 から利用できます。

「更新履歴」では、選んだ1件または全件を削除できます。履歴を消しても、旧版と設定の退避先は残ります。

「退避先」では、不要なフォルダーを選んで「ゴミ箱へ…」を押し、パスを確認します。履歴に残っていない退避先も選べます。復旧に使うものは残してください。空き容量を増やすには、ゴミ箱で対象を確認して完全に削除します。

## 0.3 系から 0.4 系へ移るとき

Ubuntu 26.04 amd64 では、まず [0.3.4](install-0.3.4.md) に更新し、ログインし直します。「その他」→「LaterStep について」→「今すぐ確認」を開き、変更内容と移行先を確認して更新します。本体だけが更新され、リモートアクセスは別途導入できます。

0.3.3 以前は、最新版が 0.4 系になると設定画面で更新を確認できません。0.3.3 以前をお使いの場合は[配布一覧](https://github.com/NBE03xxx/LaterStep/releases)から 0.3.4 を選び、下の同じ系列の端末手順で更新してログインし直してください。新しい版の動作を確認するまで、退避先を残してください。

端末で 0.3.4 から 0.4 系へ移行する場合は、下の手順に従い旧版と新版の配布物を検証します。`laterstep-update live ~/old ~/new --check-only` が成功し、変更内容を確認した場合だけ `laterstep-update live ~/old ~/new --confirm-migration` を実行します。APT がほかのパッケージの追加を必要とする場合は中止し、ログアウト後に署名済みの配布版の導入手順に従ってください。

## 0.2 系から 0.3 系へ移るとき

Ubuntu 26.04 amd64 用の 0.3 系正式版が公開されたら、まず 0.2.10 に更新してログインし直します。「今すぐ確認」を押し、移行先と変更内容を確認してから更新します。設定はそのまま引き継ぎます。正常に使えることを確認するまで、移行前の退避先を残してください。

0.2.9 以前は最新版が 0.3 系になると更新を確認できません。その場合は [配布一覧](https://github.com/NBE03xxx/LaterStep/releases)から 0.2.10 を選び、下の端末手順で更新してください。0.2.10 を経由できない場合は、導入済みの正式版と移行先の配布物をそれぞれ検証し、移行先の検証済みソースを展開します。下の手順と同じく旧版を `~/old`、新版を `~/new` に置き、次を実行します。

```bash
python3 -I ~/new/LaterStep/scripts/session-update.py live ~/old ~/new --check-only &&
  python3 -I ~/new/LaterStep/scripts/session-update.py live ~/old ~/new --confirm-migration
```

0.2.10 の同梱コマンドで系列をまたぐ場合も、実行時だけ末尾に `--confirm-migration` を追加します。対象外の OS や CPU では Ubuntu 用 deb を使わず、対応版を待ってください。

## LaterStep を使いながら更新する

同じ系列の新しい配布用 deb に更新できます。導入済みの版の deb、`SHA256SUMS`、`SHA256SUMS.sig`、`laterstep-release.pub` を `~/old` に、更新先の配布物一式を `~/new` に用意します。作業前に更新先の導入ガイド（[0.2.3](install-0.2.3.md)、[0.2.4](install-0.2.4.md)、[0.2.5](install-0.2.5.md)、[0.2.6](install-0.2.6.md)、[0.2.7](install-0.2.7.md)、[0.2.8](install-0.2.8.md)、[0.2.9](install-0.2.9.md)、[0.2.10](install-0.2.10.md)、[0.3.0](install-0.3.0.md)、[0.3.1](install-0.3.1.md)、[0.3.2](install-0.3.2.md)、[0.3.3](install-0.3.3.md)、[0.3.4](install-0.3.4.md)、[0.4.0](install-0.4.0.md)、[0.4.1](install-0.4.1.md)、[0.4.2](install-0.4.2.md)、[0.4.3](install-0.4.3.md)、[0.4.4](install-0.4.4.md)、[0.4.5](install-0.4.5.md)、[0.4.6](install-0.4.6.md)）で署名とファイルを確認してください。

**0.2.2 以前から初めて更新する場合**は、更新先の検証済みソースを展開し、その中のツールを使います。以下は一般ユーザーで実行してください。最初の事前確認が成功した場合だけ、最後の行で更新に進みます。

```bash
cd ~/new &&
  test ! -e LaterStep &&
  tar -xf LaterStep.tar.gz &&
  python3 -I LaterStep/scripts/session-update.py live ~/old ~/new --check-only &&
  python3 -I LaterStep/scripts/session-update.py live ~/old ~/new
```

**0.2.3 以降を導入済みの場合**は、代わりに同梱コマンドを使います。

```bash
laterstep-update live ~/old ~/new --check-only &&
  laterstep-update live ~/old ~/new
```

署名と deb の照合後、APT の変更対象が LaterStep だけであることを確認します。実行時は旧版と対象設定をホーム内の専用フォルダーに自動退避し、保存先を表示します。復旧時は下の例の `LaterStep-rollback` をこの保存先に読み替えてください。更新中に設定が変わると退避時点の内容とずれるため、設定の保存は更新後に行ってください。旧版と設定8ファイル分の退避先は非公開で保管してください。個別コマンド、画面モード、壁紙画像は対象外です。ほかのパッケージの変更が必要な場合は、下のログアウト後の手順を使ってください。

0.2.3 のツールでは APT が `Download is performed unsandboxed as root` と通知することがあります。専用の一時フォルダー内の検証済み deb を `_apt` が読めないため、APT が管理者権限でそのファイルを読み込んだという意味です。権限は変更せず、最後に再ログインの案内が出ることを確認してください。0.2.4 のツールでは検証済みの公開 deb を専用の場所に置き、退避先を本人だけが読める状態に保ちます。

検査が終わると端末とデスクトップに再ログインの案内が出ます。作業はそのまま続けられます。起動中の本体と内蔵の設定画面は旧版のままなので、都合のよいときにログアウトし、LaterStep にログインし直してください。

## ログアウトして更新する場合

同じユーザーで Ubuntu にログインしてください。

## 更新前

旧版の `target` にある `laterstep-session.deb` と `laterstep-session.deb.sha256` を残してください。例では旧版のソースを `~/LaterStep-old` とします。**同じ場所でビルドすると旧版を上書きします。** 旧版のファイルがなければ、この手順で元のパッケージに戻せません。

更新先の版（[0.2.0](install-0.2.0.md)、[0.2.1](install-0.2.1.md)、[0.2.2](install-0.2.2.md)、[0.2.3](install-0.2.3.md)、[0.2.4](install-0.2.4.md)、[0.2.5](install-0.2.5.md)、[0.2.6](install-0.2.6.md)、[0.2.7](install-0.2.7.md)、[0.2.8](install-0.2.8.md)、[0.2.9](install-0.2.9.md)、[0.2.10](install-0.2.10.md)、[0.3.0](install-0.3.0.md)、[0.3.1](install-0.3.1.md)、[0.3.2](install-0.3.2.md)、[0.3.3](install-0.3.3.md)、[0.3.4](install-0.3.4.md)、[0.4.0](install-0.4.0.md)、[0.4.1](install-0.4.1.md)、[0.4.2](install-0.4.2.md)、[0.4.3](install-0.4.3.md)、[0.4.4](install-0.4.4.md)、[0.4.5](install-0.4.5.md)、[0.4.6](install-0.4.6.md)）の署名とファイルを確認し、次のどちらか一方で新版を用意します。

### 配布用 deb を使う場合

検証したフォルダーで以下を実行します。退避ツールを使うためにソースを展開し、配布用 deb をツールが参照する名前でコピーします。成功すると作業場所が `LaterStep` に移ります。失敗したらここで中止してください。

```bash
(
  set -eu
  test ! -e LaterStep
  tar -xf LaterStep.tar.gz
  mkdir LaterStep/target
  deb=$(awk '$2 ~ /^laterstep-session_0[.][234][.][0-9]+_amd64[.]deb$/ {print $2}' SHA256SUMS)
  test -f "$deb"
  sha256sum --strict -c SHA256SUMS
  cp "$deb" LaterStep/target/laterstep-session.deb
  cd LaterStep/target
  sha256sum laterstep-session.deb >laterstep-session.deb.sha256
) && cd LaterStep
```

### ソースから作る場合

[別のフォルダーでビルド](gdm.md#ソースからビルドする)し、インストールする前にここへ戻ります。

## 旧版と設定を退避する

どちらの場合も、新版の `Cargo.toml` があるフォルダーで一般ユーザーとして実行します。設定は利用者ごとに退避し、パッケージの更新は PC ごとに1回行います。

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

## リモートアクセスの管理

### 設定画面から操作する場合（0.4.5 以降）

0.4.4 以前では下の端末手順を使います。以下は Ubuntu 26.04 amd64 の通常ログイン用です。作業を保存し、待受と共有を停止して、現地の「デスクトップ設定 → その他 → リモートアクセス」を開きます。

- **インストール…** で本体と同じ版の `laterstep-rdp` を追加します。再ログイン後も待受は手動です。
- **更新を確認 → まとめて更新…** で両方を更新します。「LaterStep について」も追加済みのときだけ同時更新します。
- **削除…** は追加分だけを削除します。本体と設定は残ります。
- **その他 → LaterStep について → 退避先** で署名付きの退避を選び、**パッケージを戻す…** が表示されたら対象を確認します。同じ版で追加・削除を取り消すか、両方を旧版に戻せます。現在の設定を維持します。

削除・復旧時も、現在の配布物を GitHub から取得して設定と一緒に退避します。署名・版・互換性と APT の予定を確認後、管理者認証を求めます。処理中は設定を変更せず、完了後に再ログインしてください。ほかのパッケージの変更が必要なら処理を中止します。依存の追加、通信できない場合の復旧、0.3.4 への復旧には下の端末手順を使います。

起動中と導入済みの版が異なるとき、再ログインの案内を各画面で一度だけ表示します。変更履歴では、版が変わらない場合もリモートアクセスの追加と削除を区別できます。 旧版の履歴は対応する退避物から操作を判別できる場合だけ補い、判別できない場合は「パッケージの変更」と表示します。

### 端末から操作する場合

0.4.0 以降では、待受・共有を停止し、すべての LaterStep セッションからログアウトして Ubuntu の端末で操作します。検証済みの配布物を現在の版は `~/old`、変更先は `~/new` に置きます。追加・削除だけの場合は現在の版を `~/new` に置きます。

追加前に依存が不足していれば `sudo apt install --no-install-recommends libei1 libfreerdp3-3 libwinpr3-3 python3-cairo openssl gstreamer1.0-tools gstreamer1.0-plugins-base` で内容を確認して導入します。以下から目的の1行を選び、変更予定を確認します。実行するときだけ同じ行の末尾に ` --confirm` を付けます。

- 追加　`laterstep-update bundle ~/new ~/new --with-rdp`
- 追加分の削除　`laterstep-update bundle ~/new ~/new --without-rdp`
- 両方を更新　`laterstep-update bundle ~/old ~/new --with-rdp`
- 両方を旧版に戻す　`laterstep-update bundle ~/new ~/old --with-rdp --rollback`
- 0.3.4 に戻す　`laterstep-update bundle ~/new ~/old --without-rdp --rollback`

復旧時は現在の配布物が `~/new`、戻す版の配布物または対応する退避先が `~/old` です。設定も戻す場合は移行前の退避先を使い、前述の復元手順に従ってください。再ログインして版を確認します。
