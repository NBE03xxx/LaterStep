# 第60段階　リモートデスクトップの技術検証

2026年12月31日。対象は Ubuntu 26.04 LTS amd64。[開発計画](remote-desktop.md)のうち、ログイン済みの1画面に限定した。**第61段階の試作に進む。** v0.3.3 本体やインストール先に RDP の待受は追加していない。下記の3経路は個別に動作した。LaterStep の実画面を RDP で操作する結合試験はこれから行う。

## 1　既存経路

- [ポータル](../src/portal.rs)は ScreenCast と Settings を提供する。現在の要求は出力1台、同時1件で、ロック要求中・スリープ中・一時停止中の開始を拒否する。共有の許可だけでキーボードとマウスを使わせない。
- [映像](../src/share.rs)は GPU と Pixman から最新の RGBx 画像を取り、別スレッドから GStreamer 経由で PipeWire へ毎秒10枚送る。静止時にも再送するので、遠隔側で内容が変わらない画像の再圧縮を避ける。1280×720 でも非圧縮の計算量は毎秒約35.2 MiB。これは LAN の通信量ではない。
- [キー処理](../src/workspace.rs)の App::key と [マウス処理](../src/main.rs)の motion / button は、メニューやシステム操作にも届く。入力元の検査、座標変換とキーの所有管理を先に行う。ロック、スリープ、VT 切替、出力変更、ログアウト、共有停止、ポータル切断の stop_cast 経路に遠隔セッションの失効を結び付ける。入力のみのセッションも独立に失効できる構造にする。
- 既存の `bash scripts/portal.sh` と `bash scripts/share.sh` に合格。許可拒否、許可後のストリームと FD、ポータル側・現地側の終了、ロック時の映像停止を確認。仮想画面での結果であり、遠隔入力のロック試験は含まない。

## 2　他のデスクトップ

| 参照先 | 採用する考え方 |
|---|---|
| [GNOME Remote Desktop](https://github.com/GNOME/gnome-remote-desktop) | PipeWire、libei、FreeRDP に役割を分ける。Mutter 固有の管理 API の部分は LaterStep 側で担当する。 |
| [KDE KRDP](https://github.com/KDE/krdp)・[依存](https://github.com/KDE/krdp/blob/master/CMakeLists.txt) | FreeRDP と KPipeWire の組み合わせ、設定からの有効化と共有範囲の選択を参考にする。Plasma の常駐サービスは要求しない。 |
| [xdg-desktop-portal-wlr](https://github.com/emersion/xdg-desktop-portal-wlr) | 必要なポータルだけを実装し、他の機能は既存の提供元に任せる。Screenshot と ScreenCast だけでは遠隔入力を提供できない。 |

いずれも構成の参照に限定し、ソースコードは移植していない。

## 3　RDP の候補

| 候補 | 判断 |
|---|---|
| [FreeRDP 3](https://github.com/FreeRDP/FreeRDP) | 第一候補。Ubuntu の共有ライブラリを利用し、RDP 処理を任意起動の別プロセスに隔離する。試験に使った X11 shadow サーバーをそのまま Wayland に導入しない。 |
| [IronRDP](https://github.com/Devolutions/IronRDP) | Rust の代替候補。サーバー側機能、必要な認証・映像形式、追加の Cargo 依存と再構築資料の規模を再評価する場合に比較する。 |
| [xrdp](https://github.com/neutrinolabs/xrdp) | Xorg / Xvnc との組み合わせが中心。現在の Wayland セッションをそのまま共有する初版には選ばない。 |

実測は FreeRDP のみ。速度の優劣は判定していない。第62段階で映像・入力を統合した時点で再評価する。

## 4　ポータルと仮想入力

[RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html)、[バックエンド仕様](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.impl.portal.RemoteDesktop.html)、[libei](https://libinput.pages.freedesktop.org/libei/) を参照。操作側を libei、受信側を libeis とする。

開発用に C コンパイラ、pkg-config、libei-dev、libeis-dev、python3-gi、dbus-run-session と xdg-desktop-portal を用意し、一般ユーザーで次を実行する。

```sh
bash tests/remote/probe.sh
```

[試験ポータル](../tests/remote/portal.py)は専用 D-Bus に限定する。実際の xdg-desktop-portal と模擬バックエンドを使い、CreateSession、SelectDevices、Start、ConnectToEIS を通す。許可は試験側で模擬する。[FD 試験](../tests/remote/input.c)は実際の libei / libeis で相対移動と KEY_GRAVE、KEY_ZENKAKUHANKAKU、KEY_HENKAN、KEY_MUHENKAN、KEY_KATAKANAHIRAGANA の押下・解放を検査する。Smithay の実入力には渡さない。

3回とも開始前の FD 取得拒否、開始後のイベント一致、Session.Close による既存の送信側への切断通知、終了後の再取得拒否に合格。専用バスでは対象外の Documents 用 FUSE マウントと一部ポータルの警告が出た。実アプリの許可画面、入力中のロック、IME の変換確定は未検証。

## 5　依存と再配布

- Ubuntu の試験版は FreeRDP 3.33.1+dfsg-0ubuntu0.26.04.1、libei 1.5.0-3。開発用候補は freerdp3-dev、libwinpr3-dev、libei-dev、libeis-dev。実行時候補は libfreerdp-server3-3、libfreerdp3-3、libwinpr3-3、libei1、libeis1 と既存の PipeWire。FreeRDP 本体には X11 関連の間接依存もある。Xvfb、freerdp-shadow-x11、freerdp-x11 は今回の試験用に限る。
- Ubuntu の libei1 の copyright で主部は Expat。libfreerdp3-3 は主に [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) だが、uwac の server-decoration.xml は LGPL-2.1+、ほかに BSD、Expat、フォント等の個別表示がある。全体を一律に分類しない。IronRDP はリポジトリに MIT と Apache-2.0 の表示があり、採用時は使用する crate 単位で再点検する。
- Ubuntu の依存パッケージとして解決し、今回の開発版に外部ライブラリや試験用 deb を同梱しない。配布前に実際のリンク先、生成物、ヘッダー由来部分、NOTICE、変更表示、対応ソースと再リンク資料の要否を照合する。新規依存を含む配布許可の最終判定は第64段階。Cargo.lock と現行 deb の依存は変更していない。

## 6　PVE の接続試験

Ubuntu ゲスト（4 vCPU）と手元の Ubuntu で Xvfb をそれぞれ独立に起動。ゲストの freerdp-shadow-cli はループバックだけで待ち受け、ホスト鍵を確認した SSH のローカル転送でゲストの LAN を経由した。NLA の試験専用認証、SSH 経由で照合した TLS 証明書の指紋を使用。両端で GFX を無効化し、xfreerdp の音声・クリップボード転送を無効化した。通常セッション、SPICE、利用者の認証設定を変更していない。終了後に一時ファイルの削除と TCP 待受の終了を確認した。

1280×720、24ビットで完走した4回を集計。サーバープロセスの /proc の CPU 時間差を経過時間で割り、1コアを100％とした。RSS は各区間末の値。Xvfb、SSH、クライアント、LaterStep の負荷を含まない。

| 状態 | 1回の時間 | CPU | RSS |
|---|---:|---:|---:|
| 有効・接続前の待受 | 5秒 | 0.00〜0.20％ | 18.0〜18.1 MiB |
| 接続中・静止画 | 約10秒 | 8.50〜8.70％ | 35.9〜37.0 MiB |
| 毎秒10回の全面色変更 | 約10秒 | 12.90〜13.30％ | 38.6〜38.9 MiB |

- クライアント起動から最初の指定色を検出するまで104〜144 ms（約20 ms ごとに観測）。SSH 確立は含まない。マウス操作の遅延は未測定。
- ゲスト側で xsetroot により #336699 と #cc6633 を交互に100回切り替え、受信画面の固定点を約10 ms ごとに観察した。検出した変化は順に100、100、100、90回。観測間の更新や送信側の処理も含むため、これをパケット損失率と解釈しない。各回のクライアント終了後に確立中の接続は0件。
- 最終回は両端に jp106 / jp を指定し、クライアントの配列と半角／全角のキーシンボルを確認。仮想マウスの連続移動は目標 (310, 230) に対して (309, 229)。英字と半角／全角の物理位置（X11 49）の押下・解放は届いた。警告の ZEHA（93）はこの物理位置とは別。変換・ひらがな／カタカナ・無変換は押下約200 ms 後の接続先のキー状態に現れなかった。短いイベントを取りこぼす可能性もあり、原因は未確定。
- [FreeRDP の配列表](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/locale/keyboard_xkbfile.c) と同版の scancode.h には変換（0x79）、ひらがな（0x70）、無変換（0x7b）の定義がある。次は合成した試験キーだけで RDP 受信時点と EI 送出・受信時点を個別に検査する。通常のキー入力は記録しない。

## 7　採用案と次の判定

1. 第61段階では1台・1接続・現地承認に限定する。LaterStep 内の許可状態を映像と入力で分け、RDP 用の別プロセスに必要な FD のみ渡す。RemoteDesktop 経由の要求元、セッション所有者、選択した出力、許可したデバイス、接続の世代を照合する。接続元を確認できない要求には許可を出さない。
2. まず閲覧だけ、次にキーボード・マウスを許可する。閲覧だけでは入力 FD を発行しない。撤回時は入力を先に無効化して保留イベントを捨て、遠隔側だけが押したキーとボタンを解放する。現地と同じキーを同時に押す試験を含める。ロック画面・VT 操作・共有許可画面の遠隔操作を防ぎ、復帰後に自動で権限を戻さない。
3. 単一画面と異倍率2画面で座標原点、端点、範囲外、出力変更を確認する。日本語配列の3キー、IME 切替、変換・確定、キー押下中の通信断、ロック・スリープ・終了時の失効を合格条件とする。実 RDP との結合は第62段階で再試験する。
4. 設定は「リモートアクセス」案を入口1か所にまとめる。初期値は無効。接続先、閲覧／操作、毎回の承認、認証設定、接続中の端末と切断を必要時に表示する。接続中だけステータスからも停止できるようにする。LAN 内でも暗号化と認証を必須とし、認証情報は平文保存しない。無人接続は第63段階まで有効にしない。
5. 第62〜64段階で Remmina、Windows、実際の PipeWire 映像、静止時の更新抑制、入力から描画までの遅延、通信量と長時間の負荷を測る。無効時には専用プロセス・待受とも0件を確認する。今回の静止時 CPU が高いため、X11 shadow の常駐は採用しない。
