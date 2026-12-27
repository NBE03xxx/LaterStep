# LaterStep 0.1.0-beta.1 と 0.1.0-rc.1 の既知の問題

[English](#english) · [初回ベータ版](beta-notes.md) · [正式版候補](preview-notes.md) · [導入と削除](gdm.md)

対象は Ubuntu 26.04（amd64）と GDM です。

## 症状と対処

| 症状 | 対処 |
|---|---|
| 導入直後のログイン画面で LaterStep を選べない | 利用者を選択して右下の歯車を確認します。表示されない場合は Ubuntu で `laterstep-check` を実行し、必須項目が正常なら作業を保存して再起動します。 |
| 一部の仮想マシン（q35 など）でスリープから復帰しても映像が戻らない | ロック画面を確認できるまでパスワードを入力しないでください。影響を受ける VM ではスリープを避け、作業を保存して終了してください。[検証記録](safety-recovery.md) |
| Firefox で動画再生中に画面が消灯することがある | [再生試験](phase15.md)では音声トラックと消灯抑制の経路で結果が異なります。必要な間だけ電源管理で自動消灯を調整し、終了後に戻してください。 |

## 利用前に

- 画面全体を共有すると、ワークスペースを切り替えても共有が続きます。非公開の内容を開く前に共有を停止してください。
- 外部モニターとタッチパッドは実機未検証です。Firefox の GPU 動画デコードは試験構成でのみ確認しています。
- [通常の不具合](https://github.com/NBE03xxx/LaterStep/issues/new/choose)には再現手順と環境を添えてください。[脆弱性は非公開で報告](../SECURITY.md)してください。

## English

The first beta and [release candidate](preview-notes.md#english) target Ubuntu 26.04 (amd64) with GDM. See [installation and removal](gdm.en.md).

| Symptom | What to do |
|---|---|
| LaterStep is missing from the login screen after installation | Select your account and check the gear menu. If it is missing, run `laterstep-check` in Ubuntu. If required checks pass, save your work and reboot. |
| Some virtual machines (including q35 configurations) lose video after resume | Do not type your password until you see the lock screen. Avoid suspend on affected VMs. Save your work and shut down instead. |
| The screen may blank during Firefox playback | Results vary with the audio track and idle inhibition method. If needed, temporarily adjust the display timeout in power settings and restore it afterwards. |

- Full-screen sharing continues across workspaces. Stop sharing before opening private content.
- Physical external monitors and touchpads still need testing. Firefox GPU video decoding has only been verified in a test configuration.
- Include steps and setup in [bug reports](https://github.com/NBE03xxx/LaterStep/issues/new/choose). [Report vulnerabilities privately](../SECURITY.md).
