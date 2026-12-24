# アプリケーション互換性

## 全画面と最大化

アプリが全画面を要求すると、指定された画面を使う。指定がないときは窓が最も広く重なる画面を選ぶ。LaterStep のタイトルバーと枠を外し、その画面の Dock・Clip・実行中アイコンは「常に表示」でも隠す。必要なときは画面端への押し込みで呼び出せる。最大化では従来どおり常時表示の余白を確保する。

全画面に入る前の位置と寸法を、最大化前の記録とは別に保持する。解除時には元の画面の通常サイズまたは最大化状態に戻す。アプリの全画面ボタンに加えて Alt＋Space の「全画面表示を解除」や Alt＋F10 でも解除できる。アプリ内の動画やページの表示切り替えには、まずアプリ自身の操作を使う。

Chrome の XWayland 版で、全画面に入ったときに一時表示される案内が入力先になる現象を再現した。X11 の override-redirect 窓は表示時に入力先を奪わず、描画では親の前に出す。全画面の窓にフォーカスがあれば「常に手前」の窓より前に表示し、マウスの判定も同じ順序にする。

## 仮想画面での試験

[試作の検証手順](prototype.md)に従って試験版を `target/laterstep-smoke` に用意し、通常版は `cargo build --locked` で作成する。Wayland の仮想画面で、各試験は専用のセッションバスで実行した。実行例は `dbus-run-session -- bash scripts/fullscreen.sh wayland video`。2画面の試験には両方の窓を同時に描画できる親環境を使う。

| 試験（scripts/ 以下） | 確認した範囲 |
| --- | --- |
| `fullscreen.sh`、`fullscreen.sh x11` | GTK 4 の実要求で通常 → 全画面 → 通常 → 最大化 → 全画面 → 最大化 → 通常。位置、寸法、入力先、枠の操作禁止、常時表示の一時解除 |
| `LATERSTEP_SCALES=Nested-1=1,Nested-2=1.25 bash scripts/fullscreen.sh wayland dual` | 左の通常窓と最大化窓から右を指定。右の1024×640論理ピクセル全域に表示し、左の Clip と実行中アイコンを維持。解除で左に復元 |
| `fullscreen.sh wayland video`、`fullscreen.sh x11 video` | Chrome と `BROWSER_TEST=brave-browser`。GStreamer で生成した無音の VP8 動画を一時プロファイルで再生し、全画面で12フレームの通知を受けてから解除。Chrome の Wayland 版は125%でも確認 |
| `ime-matrix.sh` | GTK 3・4、Qt 5・6の各2経路、XIM、Chrome・Brave・VS Code の自動選択と各2経路、Flatpak の計19通りで[日本語変換](input.md) |
| `appearance.sh wayland data`、`appearance.sh x11 data` | GTK 4 と Qt 6 で日本語を含む長文と PNG を双方向に転送。末尾に `keep` を付けてコピー元終了後も照合 |
| `file-drop.sh`、引数 `reverse`、`x11`、`code` | Wayland の GTK 4 と Qt 6 で日本語・空白・記号を含む2ファイルを双方向に受け渡し。GTK から XWayland の Qt と VS Code にも転送。VS Code では貼り付けと保存も確認 |
| `file-chooser.sh` | セッションと同じ GTK ポータルで保存・開くの URI が一致。Esc では URI が返らず、応答値は2。標準のキャンセル応答1と区別する |
| `portal.sh`、`share.sh` | 専用の試験用 ScreenCast ポータルで拒否・許可・停止、2画面それぞれで待機中とアプリ表示時の映像を3フレームずつ検査。停止後もセッションを維持 |
| `rootless.sh lazy`、`LATERSTEP_STATE_TEST=1 bash scripts/title-drag.sh gtk-state` | XWayland 遅延起動と窓操作、最小化と Dock・Clip からの復元 |

## 実機での確認結果と残る課題

利用者が実機でウィンドウの最大化、全画面表示、ファイルの保存、ファイル選択のキャンセルが正常に動作することを確認した。以下はアプリ別の回帰試験と残る課題。

1. Chrome・Brave で通常の窓と最大化した窓の両方から動画を全画面にする。案内が出ている間にも Esc が効き、元の寸法に戻るか確認する。ブラウザー全体の F11 も往復する。
2. 普段使うエディターとファイルマネージャーで日本語名のファイルを開き、別名保存後もファイル名が正しく表示されるか確認する。機密情報を含まない試験用データを使う。
3. 動画試験ではブラウザーの GPU を無効にした。実機では GStreamer の VA-API デコードと Firefox の動画再生を確認した。Firefox でのハードウェアデコード、音声同期、長時間再生中の消灯抑制、外部画面の抜き差しは未確認。
4. [第15段階](phase15.md)で逆方向のファイルドラッグ、Flatpak の文書許可と共有ポータルを検証した。通常ログインでも Firefox Snap で日本語入力・変換・確定と画面共有を確認した。

## Electron の最大化と復元

2026年12月24日。実機の Codex で右上のボタンとタイトルバーのダブルクリックが効かない事例があった。通常の窓を少し縮めてからボタンを押すと最大化でき、X11 の縦・横両方の最大化フラグを確認した。

[Electron の仮想画面試験](launcher.md#入力先の復元と-electron-の回帰試験)で、最大化後に通常サイズの ConfigureRequest を注入すると、最大化の記録を残したまま窓が縮む現象を再現した。最大化中は現在の寸法と位置を返し、復元後に通常の変更を受け付ける。XWayland と Wayland で右上のボタン、タイトルバーのダブルクリック、元の寸法への復元、Alt＋F10 を確認した。実機の Codex が同じ順序で要求を送ったかは未確認。

同日の修正後の実機試験では、Codex の右上のボタンとタイトルバーのダブルクリックの両方で、最大化と元のサイズへの復元を確認した。
