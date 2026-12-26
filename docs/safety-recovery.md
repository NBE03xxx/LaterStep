# 第13段階　安全性と復旧

[第12段階の Ubuntu 26.04 試験機](clean-install.md)で同じ更新版 deb を再導入し、GDM、実際の swaylock、仮想キーボードとマウスで確認した。障害の注入は専用ゲスト内に限定した。ホストの電源や認証画面は操作していない。

## 障害時の操作と判定

| 項目 | 試験と結果 |
|---|---|
| 認証画面の異常終了 | エディターを開いてロックし、LaterStep 直下の swaylock だけを強制終了。1回目は別の PID で自動復旧。2回目は保護画面のまま待機し、Alt＋Shift＋L で認証画面を再起動できた。試験用の文字と Alt＋F4 は背後の窓に届かず、認証後もエディターは開いたままで文字の混入なし。 |
| 設定破損 | 元の設定を別途保管し、appearance.ini に不正な節を記入。退避ファイルが破損時の内容と一致し、標準のティール・68 px で起動。試験用の自動起動は抑止された。 |
| 起動失敗 | appearance.ini の位置にディレクトリを置くと起動に失敗し、GDM に復帰。元の設定を戻してログインするとグラファイト・48 px が復元され、復旧セッションでは試験用の自動起動を抑止。正常ログアウト後の次回ログインでは実行された。 |
| 共有停止 | 専用 PipeWire で受信中に手動停止とロックを別々に実行。ロック時は共有停止の後にロック画面が表示され、送信ポートが消え、停止確認後の300 msに受信フレーム数が増えなかった。ポータルの拒否、許可、終了、ローカル停止も別途確認。通常ログインでのブラウザー共有は第15段階。 |
| アプリ異常終了 | 試験用のテキストエディターだけを強制終了。実行中アイコンが消え、同じ LaterStep プロセスとセッションターゲットが稼働し、再度エディターを開けた。 |

GDM で Ubuntu を選び、GNOME で端末の起動を確認した。ゲストから laterstep-session だけを削除し、`check-clean-session.sh removed` に合格。ubuntu.desktop、GTK の個人 CSS と自動起動ファイルの一覧・内容、テーマ、アイコン、カーソル、配色、ボタン配置に差はなく、LaterStep の個人設定も試験前と一致した。

認証画面が消えて保護色だけになった場合は Alt＋Shift＋L で再表示を試す。画面が無信号、起動文字のまま、または認証画面か判断できない場合はパスワードを入力しない。試験では画面の色だけで判定せず、認証プロセスも照合する。

## スリープと復帰

休止要求、ゲストカーネルの復帰記録、仮想マシン側の休止、保護画面の表示、認証後の操作を別々に確認する。静止画での確認にはフレーム間の露出を検出できない限界がある。

- 既定の4 vCPU・Virtio GPU・s2idle では、復帰通知時にロックを維持していたが、仮想画面は起動文字のままで解除できなかった。S3 を有効にした4 vCPU 構成では GDM 起動前のカーネル異常も発生した。
- 1 vCPU・Virtio GPU・S3 では休止と復帰を確認したが、出力が無効になった。黒い無信号画面を暗色だけで判定した初回は試験用の認証入力を送ったため、表示確認として無効とした。以降は保護色 RGB(20,36,49) の占有率が99.8%を超え、swaylock が稼働中のときのみ認証を試した。通常終了に応答しなかった専用 VM は強制停止した。
- 1 vCPU・VGA・S3 では初回に仮想マシンの休止を確認し、2秒待って復帰させた。保護色が画面の99.97%以上を占め、認証後にデスクトップへ戻った。同一ログインの2・3回目もゲスト側に休止と復帰が記録され、ロック表示と解除を確認したが、仮想マシンの休止を観測できず、連続3回の休止成功には数えない。ゲストを再起動し、休止を確認後に0.75秒待って復帰させた場合も保護画面の表示と認証後の復帰を確認した。
- ディスクなしの QEMU を毎回新規起動。QMP の SUSPEND から WAKEUP まで VKMS で2003 ms と752 ms、VirGL で752 ms を観測した。試験用ロッククライアントで復帰前の解除がないことと復帰後の入力を確認。VKMS では2出力の保護と抜き差しも確認した。同一起動で3回繰り返すと QMP で1組しか観測できなかった。
- [内蔵画面での実機3回の記録](stability.md#スリープ反復の実機手順)は別の試験。今回の仮想環境での成功回数には加えない。

## 再試験

[直接出力の試験環境](integration.md)で以下を個別に実行する。待ち時間は休止イベント受信後から復帰要求までのミリ秒で、指定範囲は500〜10000。各回のログは次の実行前に保存する。

```sh
python3 tests/test_vm_wake.py
python3 tests/sleep-repeat.py
python3 tests/session_monitor.py
LATERSTEP_VM_SESSION=1 bash scripts/kms-vm.sh vkms
LATERSTEP_VM_SESSION=1 LATERSTEP_VM_WAKE_MS=750 bash scripts/kms-vm.sh virgl
LATERSTEP_VM_SESSION=1 LATERSTEP_VM_WAKE_MS=750 bash scripts/kms-vm.sh vkms
```

入れ子の画面での確認には Xvfb 上で `scripts/lock.sh` と `scripts/share.sh`、Weston 上で `scripts/resume.sh` と `scripts/portal.sh` を使った。共有試験は Weston 上では完了せず、Xvfb での結果を採用した。

## 残る確認

VGA でも S3 試験後にゲストで電源断を要求すると黒画面のまま VM が停止せず、強制停止した。試験前の VM 定義に戻して差分がないことを確認し、GDM 起動と通常の電源断を再確認した。

Virtio GPU の復帰時に表示を失う原因は未特定。VGA への変更は比較試験に限り、利用者の既定値は変更していない。

## GNOME での比較試験

LaterStep を削除した Ubuntu 26.04 で、QEMU 10.2.1、libvirt 12.0.0、pc-q35-10.2、KVM、1 vCPU、6 GiB、1280×800、S3 有効の条件で比較した。更新版のカーネルは一時差分ディスクにのみ導入した。仮想マシンが pmsuspended になったことを確認し、2秒待って復帰を要求した。

| GNOME のゲストカーネル | 仮想ビデオ | 復帰時の観測 |
|---|---|---|
| 7.0.0-14-generic | Virtio GPU | GNOME Shell は生存し DRM は active=1。仮想画面は Display output is not active。 |
| 7.0.0-48-generic | Virtio GPU | 同じ現象。ゲストで tty2 から tty3 に切り替わったことを確認しても出力は戻らない。 |
| 7.0.0-48-generic | VGA（bochs-drm） | GNOME の認証画面を表示。QMP で休止から復帰まで2.292秒。 |

- **表示消失**は LaterStep を使用しない環境でも再現した。比較した範囲では仮想ビデオの選択に依存し、更新版カーネルだけでは解消しない。xHCI の再初期化は VGA でも記録され、このメッセージだけで表示障害を判定できない。virtio_gpu、QEMU のデバイス処理、表示経路のどこで状態が失われたかは未特定。
- **反復休止**は VGA でも問題が残る。GNOME のロックを保ったまま2回目を要求すると、カーネルでは S3 の開始と終了が各2件、suspend_stats/success も2。継続監視した QMP では SUSPEND と WAKEUP が各1件で、2回目の休止時間は確認できない。ゲスト側の件数だけで合格にしない。
- **電源断**は VGA でも復帰後のゲストの電源断要求で黒画面のまま VM が稼働し続けた。試験 VM に限り強制停止を実施。元の VM 定義に戻し、一時差分ディスクを削除した。
- 同一ログインで3回の休止と復帰を確認する課題は継続する。次の比較では QEMU の版やマシンタイプを一つずつ変える。PVE での再現性は未確認。長時間の待機測定と休止試験を分ける。

## ディスクなし VKMS での反復 S3

2026年12月22日、KVM の既存 VM とは別に、QEMU の TCG とディスクなしの Ubuntu カーネル 7.0.0-48 環境で実行した。LaterStep と試験用ロッククライアントを起動し、2出力でロック中のフレームを照合した。

```sh
LATERSTEP_VM_SESSION=1 LATERSTEP_VM_SLEEP_CYCLES=3 bash scripts/kms-vm.sh vkms
```

ゲストでは3回の復帰、各回のロック表示、解除後の画面と入力復帰を確認した。2・3回目は復帰前後のロック画面のハッシュが各出力で一致した。QMP が記録した休止・復帰は1組、約2.002秒。ゲストの3回の記録をもって3回のS3成功とは判定せず、試験は不合格とした。仮想表示の復帰と連続S3の原因調査を継続する。実機の電源と既存の PVE ゲストは操作していない。

## 第19段階の再確認

非公開候補 `2c814cc` と同じ実装で、入れ子の2出力での swaylock 異常終了後の自動復旧・手動再起動、専用ポータルの拒否・許可・停止、専用 PipeWire の受信中の停止を再確認した。ロック表示より先に共有が停止し、停止後の300 ms に受信フレームは増えなかった。模擬復帰、セッション監視、ソース試験も通過した。実機での反復、起動障害と破損時の確認は上記の既存記録と区別する。Virtio GPU 復帰と連続 S3 は引き続き未解決。

候補の3コミットに対し `python3 scripts/review-history.py` を実行。現在の271オブジェクトに PNG 16枚、PNG のメタデータ検出なし。既知の秘密鍵、トークン形式、認証情報入り URL、プライベート IP の一致なし。パス、メール、代入の一致は別途目視点検する。検出対象外の形式まで保証しない。

### 依存の勧告

[OSV の crates.io 一括データ](https://osv-vulnerabilities.storage.googleapis.com/crates.io/all.zip)から撤回済みを除く3,236件を取得。固定275件に対し版一覧とバージョン範囲を簡易照合した。Git のコミット範囲は対象外。公開直前に最新データで再確認する。

- [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html) は pixman 経由の paste 1.0.15、[RUSTSEC-2026-0196](https://rustsec.org/advisories/RUSTSEC-2026-0196.html) は Smithay 経由の cgmath 0.18.0 の保守終了。上流の依存更新を追跡する。
- [RUSTSEC-2026-0197](https://osv.dev/vulnerability/RUSTSEC-2026-0197) は同じ cgmath の行列操作に関する勧告。取得したデータには修正版の記載がない。

### cgmath の影響確認

2026年12月25日、[OSV の個別データ](https://api.osv.dev/v1/vulns/RUSTSEC-2026-0197)と[上流の報告](https://github.com/rustgd/cgmath/issues/565)を確認した。Matrix2、Matrix3、Matrix4 で同じ列を指定して `swap_columns` を使うと未定義動作になり得る。固定版 0.18.0 は勧告対象で、確認時の crates.io の最新版も 0.18.0。

**現行の固定構成では問題の処理に至る呼び出し経路を確認できなかった。** 依存は維持し、初回ソース候補をこの勧告だけで差し止めない。勧告を監査の除外リストには入れない。修正版の提供、Smithay の更新、描画経路の変更時と公開直前に以下を再確認する。該当処理への経路が生じた場合は判定を保留し、修正版への移行か該当経路の回避を検討する。

1. `cargo tree --locked -i cgmath` を標準、`--features kms`、`--all-features` で比較した。いずれも LaterStep → Smithay 0.7.0 → cgmath 0.18.0 の1経路。
2. 固定版のソースを `rg -n -w swap_columns` で確認した。LaterStep と Smithay の src には該当なし。cgmath の src では structure.rs のトレイト宣言1件と matrix.rs の実装3件のみで、内部からの呼び出しもなかった。Smithay は backend/renderer/mod.rs と gles/mod.rs で Matrix3 を使い、出力の向きや描画位置の変換を行う。
3. Ubuntu 26.04 amd64 で `cargo build --locked` と `cargo build --locked --features kms` の各直後に `nm -C target/debug/laterstep` で照合した。両方で cgmath を含む行は29件、うち Matrix3 は18件、swap_columns は0件。インライン展開などで名前が残らない場合があるため、シンボルはソース調査を補う材料とした。将来の版や別構成にはこの判定を適用しない。

## 第33段階　仮想チップセット別の再試験

2026年12月26日、Linux 7.0.0-56、QEMU TCG、VKMS 2出力で、仮想マシンの種類だけを変えて比較した。

```bash
LATERSTEP_VM_SESSION=1 LATERSTEP_VM_SLEEP_CYCLES=3 bash scripts/kms-vm.sh vkms
LATERSTEP_VM_MACHINE=pc LATERSTEP_VM_SESSION=1 LATERSTEP_VM_SLEEP_CYCLES=3 bash scripts/kms-vm.sh vkms
```

- 既定の q35 ではゲストが3回の復帰・解除を報告したが、QMP は1組のみ（2,002 ms）。従来どおり不合格とした。
- pc（i440FX）では2試行とも各3組を確認した。再試験では2,001、2,002、2,001 ms。両出力で保護画面を確認し、解除後の入力も復帰した。初回の休止前と解除後で PSS は52,279 → 49,457 KiB、ファイル記述子は43 → 43。
- この比較で仮想マシン構成による差を再現できた。q35 の原因の特定、仮想 GPU の復帰、実機での全構成の確認は別途必要。既定の構成と QMP による合格条件を維持する。
