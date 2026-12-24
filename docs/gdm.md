# GDM からの起動と実機の電源試験

Ubuntu 26.04 のローカル試験用。通常の Ubuntu セッションと並べて LaterStep を追加する。既存のセッションファイルや GDM の設定は変更しない。導入処理で GDM を再起動しない。導入前から開いていたログイン画面に選択肢が現れない場合がある。[新規導入試験](clean-install.md)を参照。

## 「ソフトウェア」から更新して再起動する

GDM から起動した LaterStep は、セッションバスの `/org/gnome/SessionManager` で `org.gnome.SessionManager.Reboot` を受け付ける。既に名前を使用中のセッションがある場合は登録を見送る。対応する操作は再起動のみ。通常のウィンドウ内実行とテキスト端末からの直接起動では登録しない。

「ソフトウェア」で更新に伴う再起動を選ぶと LaterStep が確認メニューを開く。作業を保存し「再起動」を確定すると Control Center と同じ経路で要求する。「キャンセル」、メニュー外のクリック、Esc、確認中の要求元の終了で取り消す。画面ロック中と他の確認中は受け付けない。認証の要否はシステムの権限設定による。

Ubuntu 26.04 の実機では GNOME Software 50.0 が上記の呼び出し先を見つけられずに失敗していた。同版の `src/gs-common.c` と `src/gs-updates-section.c` で再起動と失敗時の更新予約取り消しを確認した。更新の予約は要求元が管理する。起動記録の `reboot-service=ready` は受付開始を示す。[GNOME Software 50.0 のソース](https://download.gnome.org/sources/gnome-software/50/gnome-software-50.0.tar.xz)

動作試験は [smoke-test ビルド](prototype.md) を用意して `bash scripts/reboot.sh` を実行する。専用の仮想画面とセッションバス上で重複要求、取消、要求元の終了と確定を試し、模擬再起動が1回だけ記録されることを確認する。

## 導入

新規環境の推奨パッケージ、更新後の確認と旧版への戻し方は[配布と導入環境](distribution.md)を参照。

[直接出力のビルド環境](integration.md#物理出力の直接制御とホットプラグ)に加えて dpkg-dev、desktop-file-utils が必要。プロジェクトのルートで次を実行する。

```bash
bash scripts/build-session.sh
(cd target && sha256sum -c laterstep-session.deb.sha256)
sudo apt install ./target/laterstep-session.deb
laterstep-check
```

初回は日本語入力などの推奨パッケージも導入する。推奨項目を導入済みで更新範囲を絞る場合は `sudo apt install --no-install-recommends ./target/laterstep-session.deb` を使える。

[セッション一覧を読み込む GDM の実装](https://github.com/GNOME/gdm/blob/main/libgdm/gdm-sessions.c)に合わせて `/usr/share/wayland-sessions/laterstep.desktop` を配置する。実行ファイルは `/usr/libexec/laterstep/` にコピーされる。開発ツリーを更新した場合は上記の手順で再ビルド・再導入する。

専用セッションでは logind と DRM/KMS を使い、XKB の配列は環境変数または `/etc/default/keyboard` の設定を使う。画面共有はポータルの要求を待ち、許可後に送信を始める。XWayland は最初の X11 接続時に自動起動する。[アプリの起動方式](integration.md#アプリの起動方式)を参照。既存の LaterStep 設定を読むため、Dock にミキサーがない場合は背景を右クリックして「コントロールセンター」を選ぶ。

### デスクトップサービスの起動

GDM に `DesktopNames=LaterStep` を伝える。Wayland ソケットを確保した後、GDM の直接出力時だけ `dbus-update-activation-environment --systemd` で `WAYLAND_DISPLAY`、`XDG_CURRENT_DESKTOP`、`XDG_SESSION_TYPE` と、X11 の待ち受けを準備できた場合は `DISPLAY`、`XAUTHORITY` を登録する。アプリから呼び出されるサービスも同じ画面を利用するため、同一利用者の別のグラフィカルセッションと並行して試験しないこと。通常のネスト実行や専用端末での試験では変更しない。

パッケージに `laterstep-session.target` を含め、ログイン中はユーザーの `graphical-session.target` に結び付け、終了時に LaterStep のターゲットを停止する。`/usr/share/xdg-desktop-portal/laterstep-portals.conf` で GTK 用のポータルを優先する。ScreenCast は [LaterStep のバックエンド](phase15.md)を指定し、GNOME 用の設定は変更しない。セッションログの `activation=ready` は環境の登録成功、`window=submitted` は最初の窓を含む描画要求を示す。`xwayland=listening` は接続待ち、`xwayland=ready` はサーバー本体とウィンドウ管理の準備完了を示す。アプリ名や入力内容は保存しない。

### 2026年12月19日のアプリ起動試験

- GDM の2回の試験でエディターとターミナルが表示されなかった。システムログではエディターからのポータル呼び出しがタイムアウトし、GNOME バックエンドは依存関係のエラー、GTK バックエンドは表示先のエラーで失敗した。ターミナル固有の原因はログから特定できなかった。IME とトレイはこの時点では未確認。
- [試験版](prototype.md)を用意し、GNOME の端末で `bash scripts/login-apps.sh` を実行する。表示先を持たない専用バスに LaterStep の表示先を登録し、実際の GNOME Text Editor と Ptyxis が描画されることを確認する。ホストの systemd 環境は変更しない。変換試験を追加する前の計測では、GTK 用ポータルが起動し、試験開始からエディターまで515 ms、続くターミナルまで累計698 ms。専用バスでの結果であり GDM の実測とは区別する。
- 更新後の GDM 実機でエディターの起動と入力モードの切り替えを確認した。「ひらがな」で英字が入力されたため、[IME の変換試験](integration.md#日本語入力)を追加した。トレイは自動起動が無効で、アイコンの表示は未確認。
- 次回はログイン直後にカーソルが1個だけか確認し、背景メニューの「エディターを開く」で「日本語」を変換・確定する。「アプリケーション」→「システム」→「Terminal」（Ptyxis）と [トレイ](integration.md#システムトレイと自動起動) も確認する。

### 2026年12月18日の導入確認

Ubuntu 26.04.1、GDM 50.3 で `laterstep-session` と `libseat1` を導入した。パッケージの整合性、実行ファイルとビルド結果の一致、共有ライブラリの解決、Ubuntu・GNOME・LaterStep の3件のセッションファイルを確認した。

### 2026年12月18日の実機試験結果

GDM から起動した5回のセッションすべてで初回の描画要求を確認した。時刻は日本時間。

| 時刻 | 確認内容 |
| --- | --- |
| 23:05 | ログアウトを確定し、`logout=confirmed` と `exit=0` を記録した。 |
| 23:07 | `power=request poweroff` と `power=accepted` を記録した。システムログでも23:07:23に `poweroff.target` への到達を確認した。 |
| 23:08 | 電源投入後の新しいブート ID で描画を確認し、再度ログアウトして正常終了した。 |
| 23:14 | LaterStep が `power=request reboot` と `power=accepted` を記録した。23:14:07 に logind が再起動を開始し、23:14:10 に systemd が `reboot.target` に到達した。 |
| 23:14:29 以降 | 新しいブート ID で起動し、GDM から LaterStep にログインした。初回の描画要求に続き、ログアウトと正常終了（`exit=0`）を確認した。 |

確認画面で「キャンセル」にポインターを合わせると直上の注意書きまで選択色になった。修正版では見出しの色を維持し、注意書きは通常色のままにした。`bash scripts/power.sh` で4操作それぞれのキャンセル、注意書き、実行項目、メニュー外にポインターを移動し、各行の強調状態を検証した。操作者は修正版の実機試験で、「キャンセル」にポインターを合わせても注意書きの色が変わらないことを確認した。

## 実機試験

作業をすべて保存する。GNOME のログアウトでこの手順を開いた端末やチャットも閉じるため、必要に応じて手順を別の端末に控える。ほかの利用者の作業や更新処理がある場合は電源操作を行わない。ログインパスワードは GDM の認証画面で入力する。

1. Ubuntu からログアウトする。ログイン画面でユーザー名を選び、歯車から LaterStep を選んでログインする。Clip、Dock、マウス操作を確認する。
2. 右上のミキサー →「電源」→「ログアウト」を選び、確認画面でも「ログアウト」を押す。ログイン画面に戻ることを確認する。
3. 再び LaterStep にログインし、同じメニューから「再起動」を選ぶ。一度キャンセルし、改めて選んで確定する。PC が自動で再起動し、ログイン画面に戻ることを確認する。
4. LaterStep にログインし、「シャットダウン」も同様にキャンセルと確定を試す。電源が切れて自動再起動しないことを確認してから、自分で電源を入れる。
5. ログイン画面でユーザー名を選び、歯車で **Ubuntu** を選び直す。以前 GNOME を選んでいた場合は GNOME に戻す。各段階の結果を記録する。

途中で異常があれば次の電源操作に進まない。LaterStep は Ctrl＋Alt＋Esc でも終了できる。ログイン画面に戻ったら Ubuntu を選ぶ。画面が応答しない場合は Ctrl＋Alt＋F3 でテキスト端末に移り、`loginctl list-sessions` で状態を確認する。強制電源断や GDM 全体の再起動は通常の試験には含めない。

## 復帰後の確認

`~/.local/state/laterstep/session-*.log`（XDG_STATE_HOME を指定した場合はその直下の laterstep）に、起動ごとのブート ID、最初の描画要求、IME とトレイの準備、自動起動の対象件数、トレイへの新規登録、ログアウトと電源要求、終了状態を記録する。入力内容やクライアントの出力は記録しない。ログは本人のみ読み書きできる。

```bash
ls -lt "${XDG_STATE_HOME:-$HOME/.local/state}/laterstep"/session-*.log
journalctl --list-boots --no-pager
```

`frame=submitted` は初回の描画要求で、表示の目視確認は別途行う。ログアウトは `logout=confirmed` と `exit=0` を確認する。再起動は `power=request reboot`、電源断は `power=request poweroff` を記録する。終了処理でログが途切れる場合がある。要求の記録だけでは実行成功を判定できないため、ブート ID の変化、前回起動のシステムログ、操作者の観察を照合する。

`autostart=eligible count=N` は自動起動の対象件数を表す。実際にアイコンが登録されると `tray=registered` を記録する。Dropbox の補助表示は `tray=fallback` として区別する。常駐サービスにはアイコンを持たないものもある。

ログイン画面のポインターが静止したまま残るとの報告を受け、出力の設定時と端末復帰時に各画面のハードウェアカーソルを非表示にし、LaterStep が描画するカーソルだけを使う。GDM 実機ではログイン直後にポインターを動かして確認する。

VKMS に各画面のカーソル用プレーンを追加し、2画面の再接続と端末切り替えを試験した。VKMS と VirGL でカーソルの非表示要求にエラーが出なかった。実際のログイン画面からの引き継ぎは実機で確認する。

## 登録の解除

Ubuntu に戻ってから `sudo apt remove laterstep-session` を実行すると、追加したセッションとその実行ファイルを削除できる。個人設定と試験ログは保持される。
