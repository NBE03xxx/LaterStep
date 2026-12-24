# 公開候補の依存関係と表示文書

Ubuntu 26.04 amd64 向けの 0.1.0 開発版が対象。[初回点検](publication-audit.md)と[版ごとの一覧](cargo-audit.tsv)も参照。

## 配布範囲

- ソース候補には LaterStep の MIT 表示、Smithay の表示、補足資料、Cargo.lock を含める。Cargo の依存ソース一式とビルド済みバイナリは含めない。[画面例のクレジット](images/README.md)を画像とともに維持する。
- deb はローカル試験用とする。KMS の依存172件中5件は MIT 宣言を確認したが、固定版の表示文書を取得できていない。下の確認が済むまで deb の一般配布は保留する。全プラットフォームの依存275件ではこの5件を含む32件が要確認。
- 表示文書の有無は点検の一項目。MPL のソース同梱、プロトコルや生成物の表示、画像、署名は別途確認する。MIT の条件は [OSI の原文](https://opensource.org/license/mit) を参照。

## 上流との再照合

[Cargo の公開インデックス](https://index.crates.io/config.json)の各パッケージの最終掲載版、チェックサム、取り下げ状態を Cargo.lock と照合した。下記5件とも同じ版で、取り下げはなかった。各 crate の Cargo.toml.orig と .cargo_vcs_info.json を読み、対応する Git ツリーの全項目を確認した。いずれも独立した LICENSE、LICENCE、COPYING、NOTICE、COPYRIGHT は見つからなかった。

| 対象と固定版 | 再確認した上流 | 次に確認する内容 |
|---|---|---|
| [drm-fourcc 2.2.0](https://github.com/danielzfranklin/drm-fourcc-rs/tree/7b9f80060ffd4b35cd236437e65a17fb517d163c) | [後続の LICENSE](https://github.com/danielzfranklin/drm-fourcc-rs/blob/1ad1a978a9aaa78ff0016cc7013787e4d1d68682/LICENSE) は収録済みの補足と同一 | 2.2.0 に適用する著作権表示と許諾文を確認する。 |
| [libseat 0.2.4](https://github.com/PolyMeilex/libseat-rs/tree/00a7f14ae1cac8e475ec90bfdfb05884f53e1d0c) と [libseat-sys 0.2.0](https://github.com/PolyMeilex/libseat-rs/tree/cfc67eeb449b5a034a192a2fa8d23ca44d59832d) | [再確認時のツリー](https://github.com/PolyMeilex/libseat-rs/tree/1d2a9cc4e665b23d4209ba336d3e041bc77521cd) にも表示文書なし | Rust の2パッケージに共通の表示を使えるか、版ごとに確認する。 |
| [pixman 0.2.1](https://github.com/cmeissl/pixman-rs/tree/92f4f9c716d031d9c9c015ebe5fba49a771c5252) と [pixman-sys 0.1.0](https://github.com/cmeissl/pixman-rs/tree/ce00d51354470a0130e25b318d2cbabc19323a4e) | 調査時の先頭は pixman 0.2.1 のコミット | Rust バインディングの各版に対応する表示を確認する。 |

上流への問い合わせ文案は次のとおり。各リポジトリについて表のパッケージ名と版を入れる。問い合わせは未送信。

> We are preparing a Linux binary distribution that uses the Rust crates listed below. Their manifests specify MIT. Could you point us to the copyright and permission notices applicable to these exact versions, or confirm which later notice covers them?

回答を得たら、適用版、出典、原文を記録する。作者欄や OS のライブラリから著作権表示を推定しない。表示の揃った互換版に更新する場合もビルドと動作を再確認する。

## 再検査

```sh
cargo fetch --locked
mkdir -p target
python3 packaging/notices.py --audit >target/cargo-audit.tsv
diff -u docs/cargo-audit.tsv target/cargo-audit.tsv
python3 packaging/notices.py --require-reviewed >target/kms-notices.txt
```

最後のコマンドは未解決の依存を列挙して非ゼロで終了する。終了値を必ず確認する。全対象を点検する場合は `--audit --require-reviewed` を使う。ローカル試験用 deb は従来どおり REVIEW 表示を残して作成できる。
