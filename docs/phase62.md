# 第62段階　ログイン後の RDP 共有試験

[開発計画](remote-desktop.md#第62段階の進め方) · [仮想入力](phase61.md) · [Windows 用の確認表](windows-rdp.md)

## 試験版の範囲

第61段階の入れ子の LaterStep を接続先にする。安定版の通常ログインや GNOME、PVE のコンソール全体は配信しない。開発中の別プロセスとして、FreeRDP 3 と libei を使用する。配布版の構成、パッケージの依存、起動時の待受は変更しない。

1. 現地のデスクトップ設定の「その他 → リモートアクセス」から1回だけ起動する。開始前はソケットを開かない。試験環境ではこのページを最初に表示する。
2. サーバーは VM 内の 127.0.0.1 の TCP 43389 だけで5分間、1接続を待つ。LAN からは SSH で転送する。SSH のホスト鍵と RDP の証明書は別々に確認する。ポートの一般公開やファイアウォールの変更は不要。
3. FreeRDP 3 の NLA を必須とし、旧 RDP セキュリティや TLS のみでのログインを許可しない。起動ごとに専用の証明書、鍵とランダムなパスワードを作る。端末に接続情報を表示するので端末ログや画面の撮影は避ける。サーバーの認証用ファイルを一時ホームのみに作り、認証後に削除する。OS のログイン認証とは分ける。
4. 認証後に RemoteDesktop と ScreenCast を要求し、現地で Esc、Alt＋Shift＋Y、Alt＋Shift＋R のいずれかを選ぶ。閲覧のみでは入力を接続しない。操作時は ConnectToEIS 経由で送信する。現地承認前は固定の案内だけを送信し、接続先の画面や入力は共有しない。接続元は SSH 転送のためループバックとして見える。
5. 試験用の独立した PipeWire グラフで返されたノード名を照合し、GStreamer で映像を受ける。1280×800 に変換して変化したタイルを送る。絶対座標は共有画面の論理寸法に戻す。画面の縦横比が異なると映像が伸縮する。音声・クリップボード・ドライブ転送は提供しない。
6. 待受中は設定から停止する。遠隔操作中は現地クリックまたはキー、閲覧中は Alt＋Shift＋S で終了する。試験窓は1セッションで終了する。拒否・認証失敗後も再試行には起動し直す。接続に使う補助プロセスは最長10分、試験環境は全体で最長15分。

## 再現手順

第61段階の開発環境に Ubuntu の freerdp3-dev、libwinpr3-dev、libei-dev、python3-cairo、OpenSSL、GStreamer の videoscale、PipeWire の pw-cli と pw-link を加える。自動試験は freerdp-x11、xvfb、xauth、python3-xlib も使う。配布物にライブラリを取り込んでいない。参照先は [FreeRDP の peer API](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/include/freerdp/peer.h)、[認証処理](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/core/peer.c)、[Microsoft の NLA の説明](https://learn.microsoft.com/en-us/windows-server/remote/remote-desktop-services/remotepc/remote-desktop-allow-access)。

```bash
bash scripts/build-remote-preview.sh
bash scripts/build-rdp-preview.sh
bash scripts/check-rdp.sh
bash scripts/remote-preview.sh rdp
```

手動試験は最後の行だけを対話端末で実行する。自動試験は Xvfb の専用画面と使い捨ての接続情報を使う。試験専用バイナリを通常セッションの起動や常駐に使用しない。

## 検証

- Ubuntu 26.04 の FreeRDP 3.33.1 で誤ったパスワードを拒否し、許可要求に進まないことを確認。正しい接続では画面、クリック、キー入力、切断を確認した。設定画面から待受を開始して停止する操作も仮想画面で検証した。
- Ubuntu 側の Remmina 1.4.43 から PVE の Ubuntu VM に SSH 転送で接続した。証明書を一時プロファイルに固定し、専用の Xvfb 上に起動した LaterStep の試験アプリが青、クリック後オレンジ、A キー後緑に変化したことを受信側の画素と送信側のイベントで照合した。切断後はポータルも終了した。PVE の通常画面はロックを維持した。この経路では合成試験専用の自動許可を使った。
- 既存の設定、RemoteDesktop、IME とロックの回帰試験に合格。通常版144件、remote-preview 版145件の Rust テストに合格し、各3件除外。Documents ポータルの FUSE 警告はこの試験の対象外。
- Windows の接続は Ubuntu 側の確認の後に実施する。直接出力への標準搭載、無人接続、認証情報の永続管理、性能と配布可否については未判定。
- 所有者が PVE コンソールから待受開始と操作許可を行った。VM の Wayland 上の試験窓は1280×800から816×587に縮小された。映像と絶対座標を相互変換するよう修正し、Ubuntu の xfreerdp で3色の変化、PVE 側で緑の PASS、現地クリックでの停止（local pointer）を確認した。元のログイン画面を直接配信する試験ではない。
- Windows では PowerShell の SSH 転送と mstsc を使う。証明書を照合する時間を考慮して、接続後の認証待ち上限は180秒とする。現地の許可待ちは30秒。試験 VM の手元用スクリプトで時刻・接続状態・定型の終了理由だけを保存し、再起動後に回収する。実際の接続情報を記した撮影用画像は Git に含めない。

## Windows 標準クライアントとの接続の切り分け

Windows 11 Home からの初回試験3回は TCP 接続後、現地の許可要求に到達せず終了した。旧版の authenticating は accept 直後に記録していたため、証明書の受け入れや資格情報の送信は確認できない。Windows 固有の原因は再試験で確認する。

- [Microsoft の接続方式の定義](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-rdpbcgr/902b090b-9cb3-4efc-92bf-ee13373371e3)と FreeRDP 3.33.1 の [交渉](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/core/connection.c#L1572-L1701)、[TLS と NLA](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/core/transport.c#L715-L757)、[Logon](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/core/peer.c#L815-L852) を照合した。HYBRID と認証を明示し、TLS 単独などへの切り替えは許可しない。
- 空の TCP 接続だけで試験が終了する問題を修正。5分の待受時間内に先頭データを最大10秒待ち、空接続は3回までやり直せる。1バイトでも届けばその接続だけを扱う。証明書は CA ではないサーバー用と明示し、名前・IP・用途を起動時に検査する。自己署名の信頼確認は接続元で別途必要。
- 状態、経過ミリ秒、終了理由だけを診断に使用する。tls-ok はサーバー側で TLS が成立した印。nla-first と nla-next は認証処理中の最初と次のメッセージの受信、nla-ok は認証成功、mcs と activated はその後の接続処理を示す。内容や長さ、入力、資格情報を保存しない。
- Ubuntu の隔離画面で5条件に合格。TLS 単独は交渉で、未信頼証明書の拒否は nla-first の前で、誤パスワードは nla-next の後で停止し、いずれも許可要求なし。NLA 指定と、空接続を先行させた端末ドメイン付き自動交渉では画面・クリック・キー・切断を確認。診断ファイルの形式も検査した。Documents の FUSE マウント警告はこの試験の対象外。
- 更新した試験 VM へ Remmina から SSH 転送で接続し、隔離画面の青・オレンジ・緑と入力、共有終了を再確認。[Windows 再試験](windows-rdp.md)は現地承認を伴う別の確認とする。

### Windows 11 Pro VM からの再試験

接続元の Windows 11 Pro VM は SPICE で操作し、SSH 転送を通して Ubuntu の試験 VM に mstsc で接続した。初回は TCP 接続から約121秒で TLS が成立し、NLA の受信2回目の直後に終了した。nla-ok と現地許可要求には到達していない。この記録だけでは資格情報の不一致と実装上の互換性の問題を区別できない。

追加診断では WinPR のエラーを定型分類に限定し、元のメッセージは保存しない。nla-integrity は整合性検査の失敗を表し、入力間違いと断定しない。Ubuntu の隔離試験で誤パスワード時の分類を含む5条件に合格し、Remmina と試験 VM の間でも3色の表示、クリック、キー入力、切断を再確認した。

Windows 11 Pro で証明書の SHA256 照合後に再試験。TCP 接続から約66秒後に TLS が成立し、その3ミリ秒後に nla-rejected となった。誤パスワードの隔離試験で記録された nla-integrity も、アカウント取得失敗を示す nla-no-credentials も出ていない。終了後の SSH の接続拒否と最初の認証失敗を区別する。

FreeRDP の core.nla に限定して [CredSSP の処理段階](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/core/nla.c#L808-L950) を定型分類に追加した。ライブラリのメッセージ本文、通信データ、認証情報を記録しない。Ubuntu の隔離試験5条件、Remmina からの SSH 転送で画面操作と停止を再確認した。

### 認証途中の切断と再接続

Windows 11 Pro の画面では接続先が 127.0.0.1、エラー 0x904、拡張 0x7。Microsoft の [OnDisconnected](https://learn.microsoft.com/en-us/windows/win32/termserv/imstscaxevents-ondisconnected) では 0x904 はソケット切断を指す。直近の VM 記録は credssp-key、2回目の credssp-reply の後、credssp-login の前に終了した。Windows の表示時刻と VM の終了時刻は約107秒ずれており、同一接続との厳密な突合はできていない。SSH 転送で後続の接続拒否も出たため、最初の切断理由と再接続時の待受不足を分けて検証する。

最初の再接続試験版では NLA で2通受信・2通送信後の次の読み取りに失敗した場合だけ、最初の未認証の接続を破棄し、5秒以内の新しい接続で1回だけ TLS と NLA を最初から行う。180秒の上限は共通。最初の証明書と一時アカウントを維持し、認証済みの状態は引き継がない。現地許可は認証成功後の1回のみ。診断には送受信の成否と再待受を定型で記録する。

Ubuntu の隔離環境で最終資格情報の受信前に読み取りを止め、xfreerdp が自動再接続して許可・操作まで進むことを4回連続で確認。通常の5条件と中断時の再接続を合わせた6条件に合格し、TLS 単独、証明書拒否、誤パスワードでは再待受なし。更新した VM と Remmina でも3色の遷移、入力、切断を確認。mstsc での効果は未確認。

### 再接続の待ち時間の検証

Windows 11 Pro の再試験で TLS 成立後に NLA の2回目の書き込みまで成功し、次の読み取りが失敗した。再待受から5.005秒後に時間切れ。2本目の TCP 接続はこの間に届かなかった。VM の記録終了から Windows の 0x904、拡張 0x7 の表示時刻まで約48秒ある。画面の接続拒否だけでは再接続の時刻や最初の切断理由は特定できない。

再待受を最長90秒に変更。最初の接続から通算180秒、再認証は1回の制限を維持する。通信の読み取り失敗と再接続の受理・時間切れを定型分類で区別する。自動再接続のタイミングに依存した隔離試験が不安定だったため、試験用の最初のクライアントを停止し、再待受開始から6秒後に別プロセスで再接続する条件に変更した。Ubuntu の6条件に合格。更新後の VM でも Remmina の画面3色、入力、共有終了を確認。Windows での再試験は未実施。

### Windows 11 Pro での認証成功と許可待ち

最初の通信終了から約80.1秒後に2本目の接続を受理し、TLS、NLA、MCS、RDP の有効化まで初めて成功した。permission から約31.3秒後にポータルが閉じ、control と view には進まなかった。Windows 側は黒い画面のままだった。初回の切断理由と、2本目が自動か手動かは未確定。

許可待ち中は Cairo で生成した日英の案内を送る。接続先の画像や個人情報を含めず、入力装置を接続する前に通信イベントを処理する。現地の30秒の承認期限は維持する。Ubuntu の隔離試験6条件に合格。通常・ドメイン付き・再接続で案内の色から青、オレンジ、緑への遷移を確認した。VM への Remmina 接続も操作と切断まで合格。Windows 上での案内の表示と許可後の操作は未確認。

### Windows のプロトコルエラーと画像形式の整合

Windows 11 Pro の mstsc に 0xD06（拡張 0x0）が表示された。直近の試験では再接続で認証と有効化が成功し、サーバーは案内画面の送信処理を終えた。Windows の表示時刻は VM の許可待ち終了より約33秒早く、受信側での表示成功は確認できていない。以前の記録では許可待ち中にクライアントが切断しても、ポータルの応答期限まで記録されなかった。切断時点を approval-disconnected として記録し、許可要求前の切断時は処理を止める。

[FreeRDP の接続元の設定読み込み](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/libfreerdp/core/gcc.c#L1187-L1199)で初期寸法が上書きされる。Demand Active 直前に試験映像と同じ1280×800を通知する。固定の32ビット非圧縮転送を見直し、[Microsoft の Bitmap Data 仕様](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-rdpbcgr/84a3d4d2-5523-4e49-9a48-33952c559485)と [FreeRDP の画面共有実装](https://github.com/FreeRDP/FreeRDP/blob/3.33.1/server/shadow/shadow_client.c#L2226-L2269)を参照した。FreeRDP の公開 API を使用して、交渉後の32ビットでは Planar、15・16・24ビットでは Interleaved RLE で画像を送る。未対応の色深度は送信前に停止する。Windows での原因の確定には同じ条件での再試験が必要。

Ubuntu の隔離試験10条件に合格。従来の6条件に1920×1080の要求と15・16・24ビットの3条件を追加し、案内画面の表示色、許可後の3色、入力、切断を確認した。15・16ビットは量子化を考慮し各色成分の差を7以内とした。更新後の VM へ SSH 転送した Remmina でも操作と切断を確認した。

### Windows 11 Pro での操作成功（2026年12月31日）

Windows 11 Pro VM を SPICE で操作し、標準の mstsc で SSH 転送先に接続した。[確認表](windows-rdp.md)のとおり 1280×800 を明示した。Ubuntu 側の試験記録では最初の通信の中断から約47秒後に再接続を受理し、TLS、NLA、32ビット Planar、案内画面送信、現地許可、操作開始（control）まで到達した。所有者の画面で遠隔操作中の表示と緑の「LaterStep • PASS」を確認した。試験アプリがクリック後に A キーを受けた場合だけ出す表示で、映像・ポインター・キーボードの往復を確認できた。

この条件で 0xD06 は再発しなかった。画像形式の変更と接続元の寸法指定を同時に行ったため、解消に必要だった変更は特定していない。初回の通信中断、寸法を省略した mstsc、Windows 11 Home の再試験、通常ログイン画面への組み込みは別の確認事項とする。

現地でのポインター操作による停止（local pointer）、試験プロセスの正常終了（終了値0）、RDP 接続の終了を確認した。第62段階の試験用画面での接続・操作・現地停止は合格とする。
