# 第56段階　Debian 13 への導入調査

2026年12月30日、Debian 13.8 amd64 の新規 KVM で、0.2.10 を基にした開発版をソースからビルドし、GDM で利用できることを確認した。正式に配布する場合は Debian 専用の deb を用意する。今回の対象は開発用のローカルビルドまで。公開版 0.2.10 の導入先は引き続き Ubuntu 26.04 amd64 とする。

## 試験環境

[Debian Cloud の trixie](https://cloud.debian.org/images/cloud/trixie/latest/) の generic-amd64 イメージを SHA512SUMS と照合し、書き込み用の差分ディスクを使用した。8 vCPU、メモリ 7 GiB、Virtio GPU。GNOME Shell 48.7、GDM 48.0、ja_JP.UTF-8、IBus と Mozc、swaylock 1.8.2 を使用した。デスクトップを追加した仮想環境であり、インストーラーの既定構成や物理 GPU の試験は含まない。

## 再試験の手順

Debian 13 amd64 の専用 VM に GNOME、GDM、Wayland セッションを用意し、Debian 公式の trixie と trixie-backports を利用する。作業にはこの段階の変更を含む開発ツリーを使う。公開済み 0.2.10 のスクリプトには `--debian13` がない。

[標準の Rust](https://packages.debian.org/trixie/rustc) 1.85.1 で固定依存をビルドすると、calloop 0.14.5 と wayland-protocols 0.32.13 が 1.86、encoding_rs 0.8.44 が 1.88 を要求して停止した。依存は変更せず、ビルド環境だけに backports の rustc・cargo 1.99.1 を導入した。

```sh
sudo apt-get update
sudo apt-get install -t trixie-backports --no-install-recommends rustc cargo
sudo apt-get install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl-dev libgles-dev libglib2.0-dev libcairo2-dev libpango1.0-dev \
  libgdk-pixbuf-2.0-dev libseat-dev libinput-dev libudev-dev libpixman-1-dev \
  libgbm-dev libdrm-dev dpkg-dev desktop-file-utils python3 gzip fakeroot
bash scripts/check-clean-session.sh clean
bash scripts/build-session.sh --debian13
bash scripts/test-session-package.sh
sudo apt-get --no-remove install ./target/laterstep-session.deb
bash scripts/check-clean-session.sh installed
laterstep-check --report
```

試験では 0.2.10 の LaterStep-rebuild.tar.xz に今回のスクリプトと検査の変更を重ねた。通常の開発ツリーでは Cargo の依存取得も必要になる。認証エージェントは APT で mate-polkit/trixie（試験時 1.26.1-4+b1）を取得し、実行ファイルと権利表示、取得元の版とハッシュを格納する。共通の自動起動登録は追加しない。共有ライブラリ依存は Debian 上の dpkg-shlibdeps で生成する。

GDM で LaterStep にログインし、同じ利用者で `bash scripts/check-clean-session.sh running` を実行する。日本語変換とロック解除を確認してログアウトし、別の端末から `sudo apt-get remove laterstep-session` と `sudo apt-get check` を実行する。GNOME にログインして `bash scripts/check-clean-session.sh removed` で確認する。

## 結果

- 空の APT 状態で必須のみ353件、推奨込み491件を解決した。隔離した dpkg で導入、整合性、修復、削除、再導入、完全削除と設定保持に合格。準備済み VM で実際に追加したのは laterstep-session と gstreamer1.0-tools の2件。任意の Blueman と power-profiles-daemon は未導入。
- 試験ユーザーのセッションを AccountsService で LaterStep に指定し、GDM でパスワードを入力してログインした。専用の認証エージェント1件とセッションの起動を確認。診断は Debian 13、amd64、0.2.10 を表示した。
- Super の一覧から GNOME テキストエディターを開き、英語配列の Alt＋バッククォートでひらがなに切り替え、nihongo、Space、Enter で「日本語」を確定した。Alt＋Shift＋L で画面が覆われ、試験ユーザーの認証で編集画面に戻った。
- Ctrl＋Alt＋Esc で GDM へ戻り、削除後に試験 VM の GDM を再起動して GNOME にログインした。clean、installed、running、removed の全検査と APT 整合性に合格。GNOME のセッション定義、GDM 設定と共通自動起動の計29ファイルは導入前と同一。試験 VM は正常停止した。
- Ubuntu 26.04 側も従来の引数で再ビルドし、隔離したパッケージ試験に合格。常用環境へのインストールは行っていない。

## 配布判断

Ubuntu 版の deb でも APT の模擬導入は通ったが、実行時の動作や同梱物の対応ソースまで保証できない。Debian では末尾が `+deb13` のローカル版だけを作り、Ubuntu 向けの候補作成を拒否する。`laterstep-update check` は対象外として終了値65を返した。

第57段階ではビルドツールを入れていない別の Debian 環境での導入と復旧を追加検証する。第58段階で配布を判断する前に、OS 別のファイル名と署名対象、認証エージェントの対応ソースと再構築資料、更新時の OS 判定と異なる OS 向けパッケージの拒否を検証する。Ubuntu 版の更新経路は分離したまま維持する。

## サポート区分

[試験サポート](distribution.md#debian-13-の試験サポート)を継続する。VM での検証結果は[第57段階](phase57.md)を参照。[Ubuntu 版のリモートログインの開発・安定化](release-plan.md#ubuntu-版と-debian-版の開発順序)が完了してから Debian 版の本格開発に着手する。正式移行は継続的な実機検証を条件とし、期限は設けない。

## Debian 実機の当面の活用

2027年1月2日、Debian 13.8 amd64 の物理 PC で GDM 48、GNOME Shell 48.7、Intel UHD Graphics 620（i915）、HDMI 接続の 1920×1080 画面、有線 LAN の 1 Gbps リンクを確認した。NetworkManager の Wake on LAN 設定は `magic`、有線デバイスのウェイクアップは有効だった。調査時点では LaterStep は未導入で、電源操作や接続試験は行っていない。

当面は既存の GNOME 環境を生かし、次の試験に使う。

| 用途 | Debian 実機の役割と確認事項 |
|---|---|
| Wake on LAN | Ubuntu 版から起動要求を受ける。電源断からの起動とスリープからの復帰を別々に試し、起動後に通信できるまでの時間を測る。 |
| RDP クライアントの互換性 | Remmina と FreeRDP から Ubuntu 版 LaterStep に接続し、表示、入力、切断・再接続を確認する。デスクトップ共有と将来のリモートログインは別々に記録する。 |
| 物理 PC 間の長時間接続 | 有線 LAN で静止と操作を繰り返し、接続の継続、画面更新、通信量、CPU とメモリの使用量を両端で記録する。VM での結果と区別する。 |
| GNOME Remote Desktop との比較 | 同じ接続元から両サーバーを比較し、画面寸法、操作内容、測定時間と通信経路をそろえる。Debian 実機を GNOME 側の接続先に使う場合は、OS・機材の違いを記録する。 |

これらは Ubuntu 版と周辺環境の試験であり、Debian 版 LaterStep の実機検証は本格開発後に行う。ビルドとパッケージの予行には引き続き Debian VM を使い、実機では Debian 専用の deb で GDM からの起動、GNOME への復帰、GPU 描画、スリープ・復帰、周辺機器、更新・復旧を確認する。

## 第58段階の更新と復旧

2026年12月30日、第57段階の導入 VM を読み取り専用の親ディスクとし、新しい差分ディスクで Debian 13.8 amd64 の手動更新を検証した。[日本語の導入手順](install-debian.md)・[English](install-debian.en.md)を参照。すべてローカルビルドで、公開済みの Ubuntu 用 deb は使用していない。

| 試験 | 旧版 | 新版 |
|---|---|---|
| 系列をまたぐ更新 | 0.2.10~stable~local20261230104156+deb13 | 0.3.0~stable~local20261230113256+deb13 |
| OS 識別欄を持つ版同士 | 0.3.0~stable~local20261230105831+deb13 | 0.3.0~stable~local20261230113256+deb13 |

- 最初の旧版は OS 識別欄の導入前。旧版の deb、チェックサムと設定を prepare で退避し、APT で更新した。初回の試験用 appearance.ini はセクションが欠けていたため初回ログイン時に recovery ディレクトリへ隔離された。正しい Display セクションと session.conf を用意して旧版から再試験した。
- 新版で設定を保持し、GDM からの起動、認証エージェント1件、セッション検査に合格。新版が入ったままの復元と、LaterStep 起動中の復元をそれぞれ拒否した。ログアウト後に外観とセッションの設定を変更し、退避した deb に戻してから restore を予約した。次のログインで2ファイルが更新前と一致し、予約と処理中の印が消え、before-restore.json に直前の外観設定が残った。
- 連続ログイン中に一度 GDM の認証開始に失敗した。予約は残り、試験 VM の GDM 再起動後に旧版で復元できた。原因と更新との因果関係は未確定。常用機の GDM は操作していない。
- 2組目ではガイドの保存、導入、更新、旧版への復帰、復元予約、削除のコマンドを抽出し、VM の SSH 端末から実行した。APT の確認だけ自動応答にした。予約後に VM を再起動し、GDM でログインして旧版の起動と設定復元を確認した。削除後も設定と退避先を保持し、APT の整合性と既存27ファイルのチェックサムが一致した。
- 開発用 VM でのビルドとパッケージ検査は[配布予行](license-review.md#第58段階の再構築と配布予行)で実施した。今回の試験範囲は手動更新と復旧。公開物の署名検証、オンライン更新、実機での検証は別に扱う。

## 短時間のログアウトと再認証

2026年12月30日、前回の更新・復旧 VM を親とする差分ディスクで Debian 13.8、gdm3 48.0-2、Virtio GPU、Pixman を使用した。ログインからログアウトまでの時間は同じ PAM セッションの開始と終了の単調時計で測った。

前回の記録では約6.7秒でログアウトし、GDM がセッション未登録と判定した。続いて GNOME Shell のログイン画面で gdm-password の認証開始時に接続が閉じていた。設定復元予約を適用する前の失敗だった。

- 修正前の同一パッケージで更新や復元を挟まず、約5.5秒でログアウトして再現した。約16.2秒と約14.5秒では未登録の記録は出なかった。
- GDM 48 の[セッション起動処理](https://github.com/GNOME/gdm/blob/48.0/daemon/gdm-session.c)では、自分で登録しないセッションに対し [Wayland ランチャー](https://github.com/GNOME/gdm/blob/48.0/daemon/gdm-wayland-session.c)が[10秒後](https://github.com/GNOME/gdm/blob/48.0/common/gdm-common.h)に登録する。これより早く終了すると [GDM の画面終了処理](https://github.com/GNOME/gdm/blob/48.0/daemon/gdm-display.c)で未登録として失敗する。従来の LaterStep はこの遅延登録に依存していた。
- [起動完了通知](session.md#gdm-への起動完了通知)を追加した。GDM の設定、認証規則、他のデスクトップの起動ファイルは変更していない。再現試験で終了中セッションに残った mozc_server は修正前後を通じて同じ PID で稼働していたため、強制停止を対策に含めない。
- 修正版 `0.3.0~stable~local20261230115405+deb13` で GDM から4回連続で起動し、約4.5秒、4.7秒、2.6秒、5.6秒でログアウトした。途中の再ログイン3回に成功。各回に起動通知への応答とセッション検査の合格を確認した。未登録と認証開始失敗のログは各0件。既存27ファイルは一致した。
- Ubuntu と Debian の隔離パッケージ検査に起動定義と登録宣言の照合を追加し、両方で合格。[Ubuntu の GDM 連続ログイン](validation.md#ubuntu-2604-の-gdm-連続ログイン)は後続の互換修正で確認した。実機は未検証。修正前の配布予行セットには含まれないため、配布候補を改めて作る。

### GDM 50 対応後の再検証

2026年12月30日、[Ubuntu での互換修正](validation.md#ubuntu-2604-の-gdm-連続ログイン)を含む開発コミット `57d514b` を Debian 13.8 amd64、gdm3 48.0-2、Virtio GPU、Pixman の KVM で再検証した。システムバスで RegisterSession の引数が `a{sv}` であることを確認した。

- ビルド VM と開発側の src、scripts、packaging、portal、third_party を SHA-256 で照合した。前回同様、作業コピーでだけ試験番号 0.3.0 を使用。隔離パッケージ検査後、前回の検証用ディスクを親とする新しい差分ディスクに `0.3.0~stable~local20261230121535+deb13`（deb の SHA-256 `245200775ecf7c587ebef42faaeba7206a64ab6089a1d8de955b605ca582c31e`）を導入した。
- 導入直後に GDM を一度再起動し、以後は再起動を挟まず6回ログイン・ログアウトした。PAM の開始から終了まで順に約2.7、3.7、4.6、2.6、103.0、3.6秒。5回目は Control Center → Power → Sign Out で確認後にログアウトし、他は Ctrl＋Alt＋Esc を使った。QEMU モニターからのマウス移動が反映されず、5回目はゲスト内の仮想 USB タブレットに座標とクリックを送った。入力経路の切り分け時間も含む。
- 各回で実行中の本体が導入品と一致し、セッション検査に合格。6件のセッションログそれぞれで初回フレーム送出、登録応答、専用認証エージェントの起動・停止、正常終了を各1回確認した。全回パスワード欄に戻り、途中の再ログイン5回に成功した。GDM の未登録・認証開始失敗の記録は0件。APT の整合性と既存27ファイルの照合に合格した。
- Debian の短時間ログアウトに対する修正は互換対応後も有効と判定した。物理マウスや実機 GPU の検証、長時間試験とは区別する。試験サポートの方針に変更はない。
