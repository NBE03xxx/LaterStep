# 第15段階　アプリケーション互換性

Ubuntu 26.04 の開発機、隔離した入れ子の画面、ディスクなしの QEMU を使った。第14段階の PVE にはこの版を導入していない。以下の自動試験と、GDM から入り直した実機での確認を分ける。

## 通常ログインでの実機確認

2026年12月20日、LaterStep `0.1.0~local20261220072853` の通常セッションで、利用者が Firefox Snap からローカルの確認ページを開き、日本語入力・変換・確定、画面共有、動画再生を確認した。初回の応答待ちは確認用サーバーが先行接続を待ち続けたためで、並行処理とタイムアウトを追加した版（`24a7a2f`）で解消した。

同日、`0.1.0~local20261220113604` への更新後、外観設定で GTK テーマの対応表示を確認した。Firefox では確定済みの文字を選択し、**Ctrl＋C を使わず変換キーだけ**で再変換できた。入れ子の自動試験との結果の違いは下記に記す。

## 実装と検証結果

1. **Firefox Snap**。Firefox 162 のログに laterstep-0 への接続拒否があり、実機の Snap プロファイルが許可する名前は wayland-数字だった。GDM からの直接出力は空いている wayland-N を取得する。既存のソケットを置き換えず、隔離設定は変更しない。Firefox 専用の試験も同じ命名を使い、Snap の起動登録にはログイン中のユーザーバスを使う。手元の端末の試験で Wayland 接続、候補表示と「にほんご」から「日本語」への変換を確認。確定を判定するページタイトルの検査で終了値101が出たため、ページ準備とタイトル更新を待つよう変更。Firefox では確定を実機で確認し、保護入力欄は下記の入れ子試験で確認した。Chrome の Wayland 試験では両方に合格。
2. **Flatpak**。`bash scripts/check-document.sh` は実機の文書ポータルと org.gnome.Platform//50 で、試験用の日本語ファイルだけを一時的に読み取り許可する。原本の直接参照、隣のファイル、書き込みを拒否し、許可解除後の再実行でも参照できなかった。個別アプリの既存の広いアクセス権は変更しない。GTK のファイル選択ポータルで保存・開く・キャンセルも別途確認。
3. **XWayland からのドロップ**。`bash scripts/file-drop.sh from-x11` で XWayland の Qt 6 から Wayland の GTK 4 へ日本語・空白・記号を含む2ファイルをコピー操作で渡した。従来の引数なし、reverse、x11 も通過。Xdnd の選択所有者を確認し、一時的な入力専用窓でコピーを交渉する。ローカル URI 一覧を128 KiBに制限し、ボタン解放後に受信側へ渡す。移動、ネットワーク URI、分割転送は対象外。GTK 3 と Qt 6 の X11 送信元で通常速度と高速の試験を行った。下記の条件を参照。
4. **画面共有**。GDM の LaterStep セッションで ScreenCast 要求を受け、要求時の先頭出力を確認画面に表示する。許可前に映像送信は開始しない。ポータルの初期化失敗時もログインできる。セッションログの screencast=ready はバックエンドの登録成功を示す。専用バスで拒否、許可、ポータル側の終了、ローカル停止を確認。通常ログインでは Firefox の確認ページで画面共有を確認した。
5. **動画**。`bash scripts/video-check.sh` で生成した720pのVP9動画120フレームを実機の Radeon 860M で VA-API デコードした。GStreamer の vp9enc、webmmux、opusenc、vavp9dec が必要。Firefox で再生を確認した。Firefox Snap の実機試験ではソフトウェアデコードが選ばれた。消灯抑制は下記の音声トラックの有無を分けた試験を参照。`LATERSTEP_VM_IDLE=1 bash scripts/kms-vm.sh vkms` では可視ウィンドウが idle-inhibit を保持する5秒間、3秒の消灯期限を超えても消灯せず、解除後に消灯、自動ロック、模擬スリープ、入力復帰まで確認。実機の電源は操作しない。
6. **再変換**。日本語モードで変換キーを IME に渡し、IBus が発行する周辺文字列の削除要求を text-input-v3 に中継する。入力先と文脈の世代、選択範囲、文字境界を照合し、文字数を UTF-8 バイト数に変換する。単体試験では日本語・絵文字・選択範囲・無効な位置と古い世代を確認した。GTK 3・4、Qt 6 の通常の変換・確定も通過。実際の再変換はアプリと変換エンジンの対応に依存し、実機の Firefox では変換キーだけで成功した。入れ子の Firefox Snap では Ctrl＋C の併用で成功し、変換キー単独での成功は再現していない。次節に試験条件を記す。

今回の回帰試験では Flatpak の一時文書の権限解除、専用バスでの画面共有拒否・許可・終了・ローカル停止、VA-API の120フレーム、VKMS の消灯抑制と解除・ロック・模擬復帰が再度通過した。

## XWayland からの高速ドロップ

GTK 3 からのドラッグでは、ポインター位置に追従する32×32の窓をドロップ先と判定し、背後の GTK 4 の入力先に届かなかった。Xdnd の送信元を確認した後、X11 のルート直下で上位32窓の種類をワーカーで調べ、取り込み中だけ `_NET_WM_WINDOW_TYPE_DND` を持つ override-redirect 窓を入力判定から除外する。通常窓や他のポップアップは除外しない。

[試験用ビルド](prototype.md#日本語入力の互換性)を用意し、入れ子の画面で以下を実行する。試験用の2ファイルが順序どおりに届いた場合に合格する。

```sh
bash scripts/file-drop.sh from-gtk3
bash scripts/file-drop.sh from-x11
LATERSTEP_FAST_DROP=1 bash scripts/file-drop.sh from-gtk3
LATERSTEP_FAST_DROP=1 bash scripts/file-drop.sh from-x11
```

通常は各操作の間隔を200ミリ秒とし、高速試験では移動中からボタン解放までの間隔を20ミリ秒に設定した。実際の処理間隔は描画とイベント処理に依存する。窓の判定だけを直した段階では GTK 3 の高速試験で3回中1回失敗した。未処理の X11 イベントがある間は待たず、空のときだけ1ミリ秒待つように変更後、GTK 3 と Qt 6 で各5回連続成功した。受信側は Wayland の GTK 4。選択内容の取得が完了する前にボタンを離した場合は転送を取り消す。任意の速度での成功は保証しない。

## Firefox の動画と消灯抑制

1. `bash scripts/video-check.sh` でローカルの試験動画を作る。GStreamer によるハードウェアデコードと Firefox が選択するデコーダーは別々に確認する。
2. 通常の LaterStep セッションで AC 電源に接続する。ほかの動画や画面共有は終了し、[電源管理](equipment.md#電源管理)で AC の消灯時間を控えてから1分に変更する。ロックとスリープは変更しない。
3. `python3 scripts/firefox-video.py --audio` で一時プロファイルの Firefox Snap を起動する。全画面再生中に75秒間操作せず、消灯の有無を確認する。F11 でブラウザーを全画面にした場合は F11、動画の全画面ボタンを使った場合は Esc で戻って一時停止し、さらに75秒間操作しない。消灯時はマウスで点灯する。試験窓を閉じ、元の消灯設定に戻す。
4. `target/firefox-video-audio.txt` で診断件数と終了値を確認する。Firefox の[デコーダー初期化](https://github.com/mozilla-firefox/firefox/blob/main/dom/media/MediaFormatReader.cpp)と[消灯抑制](https://github.com/mozilla-firefox/firefox/blob/main/widget/gtk/WakeLockListener.cpp)の診断出力を参照した。生の診断出力は保存しない。

| 項目 | 読み方 |
| --- | --- |
| hardware / software | 映像デコーダー初期化時のハードウェア利用フラグ。フレーム数とは異なる |
| ffvpx / ffmpeg / libvpx | 初期化時のデコーダー名に一致した件数 |
| vaapi_frames / other_frames | VA-API とその他のフレーム出力メッセージ。いずれもゼロの場合は初期化情報や別の検証結果と照合する |
| wayland_attempt / dbus_inhibit | Firefox が出した Wayland 抑制関連の診断と D-Bus 成功通知。実際の消灯抑制は目視でも確認する |
| inhibit / release | Wayland プロトコルで確認できた抑制要求と解除 |

`python3 -B tests/test_firefox_video.py` で診断の判定を検査できる。2026年12月20日の短時間試験ではフレーム出力と Wayland 抑制・解除の集計がすべて0だったため、初期化情報と消灯抑制の診断項目を追加した。

[Firefox の動画要素の実装](https://github.com/mozilla-firefox/firefox/blob/main/dom/media/mediaelement/HTMLVideoElement.cpp)では、通常のファイル再生で音声トラックのない映像は背景用にも使われるため、動画用の消灯抑制を要求しない。比較には同じ VP9 映像を使い、`--audio` とブラウザー確認ページには無音の Opus トラックを加える。引数なしは映像のみの対照試験（`target/firefox-video-counts.txt`）。`--wayland` は試験用プロセスに限り抑制方式を Wayland に指定し、別ファイルに集計する。

2026年12月21日、実機の AC 消灯を1分に設定。映像のみでは全画面再生中も一時停止後も消灯した。ソフトウェアデコーダーの初期化は2件、ハードウェアは0件。Wayland の抑制要求・解除と D-Bus の抑制成功は記録されなかった。映像のみで `--wayland` を指定した試験も集計は同じで、内蔵画面の DPMS は2回とも Off に変化した。

無音の Opus トラックを加えると、標準起動では D-Bus 側で成功が1件記録されたが Wayland への要求は0件で、再生中も一時停止後も消灯した。`--audio --wayland` では Wayland の抑制要求と解除が各1件記録され、再生中は点灯を維持し、一時停止後だけ消灯した。いずれも Firefox の映像デコーダー初期化はソフトウェア2件。Firefox でのハードウェア支援は未達で、GStreamer の結果と区別する。

LaterStep のランチャーは `X-SnapInstanceName=firefox` の場合だけ、未指定の `MOZ_WAKE_LOCK_TYPE` に `WaylandIdleInhibit` を設定する。明示的な指定、他のアプリ、GNOME の設定は変更しない。端末から直接起動した場合や既存プロセスに合流する場合には適用されない。確認時は Firefox を完全に終了してから LaterStep のアプリメニューで起動し、下記の確認ページで同じ試験を行う。

## Firefox Snap の VA-API と DMA-BUF

2026年12月22日、Radeon 860M の内蔵画面で同じ VP9 720p 動画を再生した。各条件は一時プロファイルを使用した。LaterStep の2条件は同じネイティブ GLES、1920×1200、60 Hz。クライアントへの DMA-BUF 公開だけを切り替えた。

| 条件 | DMA-BUF グローバルの受信件数 | VA-API 初期化 | VA-API フレーム出力 |
| --- | ---: | ---: | ---: |
| GNOME Shell の比較試験 | 0 | 0 | 0 |
| LaterStep、クライアントへの公開なし | 0 | 0 | 0 |
| LaterStep、クライアントへの公開あり | 3 | 1 | 531 |

公開前の LaterStep は DMA-BUF を KMS の描画先に使用していたが、Wayland クライアントに `zwp_linux_dmabuf_v1` を公開していなかった。公開ありでは、レジストリ通知に加えてバッファ生成が4件、Firefox の VA-API フレーム出力が531件。デコーダー初期化時の汎用フラグは同じ試行でも software=1 のままだったため、VA-API の初期化、デコード済みフレーム出力、Wayland の通知を照合して判定した。GNOME 側の同動画も今回のログ上ではソフトウェア経路だった。GNOME 側の理由は未確認。

試験実装は DRM レンダーノードと GLES のインポート可能な形式を通知し、実際のインポート結果を応答する。ネイティブ GPU の明示指定時だけ有効にできる。Pixman、virgl と標準の自動描画選択では従来の経路を使う。標準有効化には、GPU と Pixman が混在する出力、新規接続、復帰時の挙動の確認が残る。Firefox の設定や Snap の隔離設定は従来のまま。

通常の GNOME 端末で `python3 scripts/firefox-video.py --decode-test gnome`、専用のテキスト VT で `bash scripts/firefox-seat.sh` を実行する。各試験窓で約15秒再生して閉じる。後者は公開なし、公開ありの順。結果は `target/firefox-decode-*.txt` に件数だけを保存する。試験開始前に `bash scripts/video-check.sh` で試験動画を生成する。

## XWayland の右クリックコピー

ChatGPT では Ctrl＋C は成功し、右クリックの「コピー」後は以前の内容が貼り付けられた。XWayland の Chrome の一時プロファイルで、メニュークリック時にキーボードの入力先が親窓から一時メニューへ移ることを再現。override-redirect の窓にはマウス操作を届け、クリックによるフォーカス移動と Alt ドラッグの対象から外した。`bash scripts/scroll-x11.sh copy` でローカルページの選択文字を右クリックメニューからコピーし、GTK 3 の別プロセスによる読み取りと Chrome への貼り付けを検査する。修正後に3回連続で成功し、ホイールと XWayland の通常起動・遅延起動の試験も通過した。

2026年12月21日、LaterStep `0.1.0~local20261221111339` への更新後、利用者が実機で ChatGPT の文字を選択し、右クリックの「コピー」でテキストエディタに貼り付けられることを確認した。

## 確定後の再変換の切り分け

初回の Firefox Snap の確認ページで「日本語」を選択して変換キーを押しても候補が出なかった。確定と同時に未確定文字を消した後、Mozc が続けて送る空の未確定文字を二重に通知しないようにした。修正後の入れ子試験では Firefox で「日本語」の確定判定に成功。利用者は全選択を目視したが、ページのタイトルによる選択判定は成立せず、変換キー送信前に LaterStep が保持していたカーソルと選択の起点は同じだった。候補表示の検査で終了値101。Chrome の Wayland 試験ではページ上の全選択を検出したが、確定後の周辺文字列が得られなかった。通常の Chrome の変換・確定とパスワード欄の直接入力は成功した。

- `bash scripts/ime-reconvert.sh` は一時ホームで専用 IBus に固定語を入力する。確定直後に全文選択を通知すると変換キーで候補が出て、Space、Enter で「ニホンゴ」に再確定できた。同じ語で選択を解除した位置だけを通知する比較試験では候補が出なかった。この試験にはブラウザーでの置き換えは含まれない。
- [試験用ビルド](prototype.md#日本語入力の互換性)で `XKB_DEFAULT_LAYOUT=jp LATERSTEP_RECONVERT_TEST=1 bash scripts/ime-clients.sh firefox wayland` を実行する。Chrome では firefox を google-chrome に置き換える。ページの状態、周辺文字列の通知の有無と選択状態、候補、再確定、保護入力欄を順に確認する。入力本文はログに残さない。
- [入力基盤](input.md)に Wayland PRIMARY を使う補完処理を追加した。`bash scripts/ime-reconvert.sh primary` では、周辺文字の削除を中継せずに再確定できた。修正後の Chrome と Brave の Wayland 試験では、text-input-v3 が選択範囲を通知しない場合も「日本語」の候補を表示して「ニホンゴ」に置き換え、パスワード欄へ直接入力できた。

### Firefox Snap での補助操作

マウスドラッグで「日本語」が全選択されたことをページ側で確認した。Firefox Snap の試験では text-input-v3 のカーソルと起点が同じで、PRIMARY の提供もなかった。一時プロファイルだけで `clipboard.autocopy` を有効にしても同じ結果だった。利用者のプロファイルは変更しない。調査時に Mozilla の [選択通知](https://github.com/mozilla-firefox/firefox/blob/main/layout/generic/nsFrameSelection.cpp)と [GTK クリップボード](https://github.com/mozilla-firefox/firefox/blob/main/widget/gtk/nsClipboard.cpp)を参照した。通知が届かない根本原因は未特定。

`bash scripts/firefox-reconvert.sh` では一時プロファイルと入れ子の画面で、全選択の後に Ctrl＋C を追加した。選択中の語の再変換候補、Space、Enter による「ニホンゴ」への置き換え、パスワード欄への直接入力まで成功。変換キーだけの試験は `XKB_DEFAULT_LAYOUT=jp LATERSTEP_RECONVERT_TEST=1 bash scripts/ime-clients.sh firefox wayland` で分けて行う。

## 実機での確認手順

[更新手順](gdm.md)に従い手元の PC で更新して LaterStep に入り直す。プロジェクトのルートで次を実行し、Firefox のアプリメニューからの起動を確認して http://127.0.0.1:8765/ を開く。終了時は端末で Ctrl＋C。ページはローカル動画を内蔵し、共有映像を保存・送信しない。

```sh
bash scripts/video-check.sh
python3 scripts/browser-check.py
```

- 入力欄で「にほんご」を変換して Enter。確定直後、同じ欄で「日本語」を選択する。まず変換キーだけを押す。Firefox で候補が出ない場合は、ひらがなモードと選択範囲を確認し、クリップボードを上書きしてよければ Ctrl＋C を押して離し、5秒以内に変換キーを押す。どちらの手順で成功したかを記録する。別の欄にフォーカスを移してから戻る試験は分けて記録する。候補を選び直し、前後の文字が欠けたり重複したりしないか確認する。
- 動画は再生・全画面・解除・一時停止を試す。消灯時間を設定済みなら、再生中と停止後で比較する。ブラウザーの再生支援の利用可否と、実際の動画に選ばれたデコーダーを区別する。
- **信頼できる試験環境でのみ共有する**。許可後の映像は同じ PipeWire サーバーの他のクライアントからも参照できる可能性がある。機密情報を閉じる。ブラウザー側の選択後、LaterStep の確認画面でまず Esc で拒否。再度要求し、対象の画面名を確認して Alt＋Shift＋Y で許可。プレビューを確認し、Alt＋Shift＋S で停止する。映像が止まらない場合はページ側の停止ボタンで終了する。ワークスペースを切り替えても画面全体が共有される。
