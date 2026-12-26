# LaterStep への貢献 / Contributing

日本語・英語のどちらでも歓迎します。[既知の問題](docs/known-issues.md)と[既存の報告](https://github.com/NBE03xxx/LaterStep/issues)を確認し、[不具合または機能提案](https://github.com/NBE03xxx/LaterStep/issues/new/choose)を選んでください。脆弱性の連絡は [SECURITY.md](SECURITY.md) に従ってください。

## 不具合と改善提案

再現手順、期待した動作、実際の動作、LaterStep の版、OS、表示倍率、関連アプリの版を添えてください。直接出力とウィンドウ内実行のどちらかも記してください。ログや画像は必要な箇所に限り、利用者名、通知、入力内容、ファイル名、接続先を取り除いてください。

開発版では `laterstep-check --report` で環境の概要を表示できます。内容を確認して必要な項目だけを貼り付けます。beta.1 では版と環境を手書きしてください。[診断と報告](docs/beta-operations.md)も参照してください。

## 開発環境

Ubuntu で通常の開発に使うパッケージの例です。Rust の stable ツールチェーン、Cargo、rustfmt、Python 3.11 以降を用意します。

```sh
sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl1-mesa-dev libglib2.0-dev libcairo2-dev libpango1.0-dev libgdk-pixbuf-2.0-dev
cargo build --locked
bash scripts/check-source.sh
```

画面や入力を変更したときは [仮想画面の手順](docs/prototype.md) で変更した操作を確認します。直接出力のビルドには [KMS の依存関係](docs/integration.md#物理出力の直接制御とホットプラグ) が必要です。電源操作や実機のスリープを通常の自動試験に含めないでください。

## 変更の提出

1. [開発方針](docs/development.md) を確認し、main から目的ごとにブランチを作ります。
2. 通常の操作、取り消し、保存後の再読み込みを確認し、該当するテストと日英の表示を更新します。見た目の変更には一時設定で撮影した画像を添えます。
3. 依存ライブラリや画像を追加する場合は、出典、利用条件、必要な表示を記録してください。既存のライセンス表示を維持し、自分が提供する変更は [MIT](LICENSE) で配布できるものに限ります。
4. 変更理由と確認した環境をまとめ、Pull Request を送ってください。実機と仮想画面の結果を区別し、未確認の範囲を明記してください。

## English

Use English or Japanese. Check [known issues](docs/known-issues.md#english) and [existing reports](https://github.com/NBE03xxx/LaterStep/issues) before [opening an issue](https://github.com/NBE03xxx/LaterStep/issues/new/choose). Development builds offer `laterstep-check --report`. Review the output before sharing selected fields. For beta.1, describe the environment manually. For security issues follow [the private reporting process](SECURITY.md). For other bugs include steps, expected and actual results, versions, display scale and whether you used a nested session or direct output. Redact personal information.

Use stable Rust with rustfmt and Python 3.11 or newer. Install the Ubuntu packages above and run `bash scripts/check-source.sh`. Branch from main, keep each change focused, and include relevant tests, documentation and translations. Describe your test environment and any gaps. Submit contributions you can distribute under MIT and preserve third-party credits.
