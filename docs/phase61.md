# 第61段階　RemoteDesktop と仮想入力

[計画](remote-desktop.md#第61段階の進め方) · [技術調査](phase60.md) · [検証一覧](validation.md)

## 利用範囲

LaterStep の入れ子画面で、指定した出力を1接続だけ共有する試作。端末内の試験クライアントで利用する。通常ビルド、直接ログイン、配布用ポータル設定は遠隔入力を提供しない。LAN の待受やログイン時の自動起動は追加しない。

- 専用ビルドに加えて環境変数と一時ポータル設定が必要。試験スクリプトはホーム、D-Bus、Wayland 接続先、PipeWire を分離する。自動試験用バイナリと手動確認用バイナリを分ける。
- バックエンドは xdg-desktop-portal の所有者を確認する。CreateSession 後に SelectDevices と ScreenCast の SelectSources を要求し、Start で現地に確認する。承認待ちは30秒。アプリ ID が空の場合は不明と表示する。
- 閲覧のみではデバイス種別のビットマスクを0とし、入力用 FD を渡さない。操作を許可すると、要求した種類に限り接続専用の libeis デバイスを作る。ConnectToEIS は同じセッション・アプリで一度だけ成功する。旧 Notify 系の入力やタッチは対象外。
- 座標は共有出力の論理座標を使う。範囲外の絶対座標は破棄し、相対移動は画面内に収める。操作先は共有画面に収まるアプリの窓に限定し、LaterStep のショートカットや許可操作を遠隔キーで実行しない。現地のキー押下、クリック、ホイールで共有を終了する。
- 失効時は遠隔のキーとボタンを解放し、利用した IME の未処理応答を世代で区別する。現地の押下は解放処理後に扱う。ロック解除や復帰による自動再接続は行わない。

## 手元の確認

通常の LaterStep の端末から次を実行する。インストールや再ログインは不要。

```bash
bash ~/codex/LaterStep/scripts/remote-preview.sh
```

1. 試験窓に確認が出たら Esc で拒否する。
2. 次の確認で Alt＋Shift＋Y を押して離し、閲覧のみの表示を確認する。
3. 最後の確認で Alt＋Shift＋R を押してすぐに離す。数秒間マウスやキーに触れず、自動入力の結果を待つ。
4. 合格の表示後、試験窓内をクリックして停止する。端末に「PASS local stop」と「PASS RemoteDesktop」が出る。途中で中止するときは端末で Ctrl＋C を押す。

試験中にパスワードを入力する操作はない。手動試験の全体は最長150秒。試験窓以外のアプリや実際の LAN 接続はこの検証に含めない。

## 再現手順

Ubuntu の開発環境で libeis-dev、libei-dev、C コンパイラー、pkg-config、GTK 4 の Python バインディングと既存の画面共有・ロック・日本語入力環境を使う。libei のヘッダーだけを展開した場合は LIBEI_INCLUDE_DIR に libei.h のディレクトリを指定できる。

```bash
bash scripts/build-remote-preview.sh
bash scripts/remote-preview.sh auto
LATERSTEP_OUTPUTS=2 LATERSTEP_SCALES=Nested-1=1,Nested-2=1.25 bash scripts/remote-preview.sh auto
LATERSTEP_REMOTE_IME_TEST=1 bash scripts/remote-preview.sh auto
```

## 検証結果

- 入れ子画面1台と2台で、拒否、閲覧のみ、操作許可に合格。許可前、閲覧のみ、二重取得、切断後の入力 FD 取得を拒否した。実際の xdg-desktop-portal を経由して PipeWire ノードを返した。試験環境では別機能の Documents ポータルが FUSE をマウントできない警告も出た。
- 1280×800 の1台目は100％。2台目は125％で論理1024×640、原点は横1280。各試験で共有対象の中央へ絶対移動後、右10・上8の相対移動先で GTK 4 のクリック座標を照合した。ボタン押下・解放、スクロールと5種類のキーを検出。範囲外と非有限値は単体試験で確認した。
- 日本語配列の変換・無変換・ひらがな／カタカナのキーコードを確認。別試験で無変換・変換の後に仮想キーで「にほんご」を入力し、Space と Enter で GTK 4 の欄が「日本語」になることを照合した。
- Shift と左ボタンを押下中に、ポータル終了、入力側切断、停止要求、現地の同じ Shift、スリープ状態の模擬、倍率変更の模擬、ロックを個別に試し、押下の解除を確認した。現地の Shift は現地側が離すまで維持した。ロックは共有停止、遮蔽、表示の順。実機の電源操作は行っていない。
- cargo fmt --check、cargo test --locked（通常144件、remote-preview 有効時145件、各3件除外）、kms と remote-preview 併用の cargo check に合格。既存の scripts/portal.sh と scripts/share.sh で閲覧許可、受信、停止、ロックを再確認した。通常ビルドは libeis をリンクしない。

## 手動確認と判定

所有者の PC 上で、1280×800、倍率100％の入れ子画面を使った。拒否に続き、閲覧のみでは `devices 0`、操作許可時は `devices 3` を確認した。試験アプリは5種類のキーと、左ボタンの押下・解放・スクロールを各1回検出し、キーの押し残しはなかった。現地のクリックで `share stopped: local pointer` が記録され、`PASS local stop` と `PASS RemoteDesktop` で終了した。

第61段階の試作は合格。第62段階の RDP 接続試験に進める。独立した PC からの RDP 接続、実機のスリープ・ログアウト、物理ディスプレイの抜き差し、長時間負荷は今回の合格範囲に含めない。入力は操作許可中に最大8ミリ秒間隔で確認する。第62〜64段階で実接続時の負荷と遅延を測る。
