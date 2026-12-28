# 旧版のソースの署名と検証

[English](signing.en.md)

0.2.0 は[6点の署名検証手順](install-0.2.0.md)を使います。

LaterStep 0.1.0 と 0.1.0-beta.1 では [OpenSSH](https://man.openbsd.org/ssh-keygen) の Ed25519 署名を使います。配布者が作成する `LaterStep.tar.gz` の SHA-256 を `SHA256SUMS` に記録し、この一覧に署名します。GitHub が自動生成する ZIP や tar.gz と、手元でビルドした deb は対象外です。

## 検証する

署名付きソースを検証するには、次の4ファイルを同じフォルダーに保存します。

- `LaterStep.tar.gz`
- `SHA256SUMS`
- `SHA256SUMS.sig`
- `laterstep-release.pub`

展開する前に、下のコマンドをそのフォルダーで実行します。公開鍵 `laterstep-release.pub` の SHA256 指紋を、配布ファイルと別の信頼できる経路で所有者から入手した指紋と照合してください。指紋が未確認の場合や、いずれかの検査に失敗した場合は作業を中止してください。

```sh
ssh-keygen -lf laterstep-release.pub -E sha256
```

指紋が一致したら、同じフォルダーで署名とチェックサムを検証します。

```sh
(
  set -eu
  signers=$(mktemp)
  trap 'rm -f "$signers"' EXIT
  awk 'NR == 1 && $1 == "ssh-ed25519" { print "NBE03xxx", $1, $2 }' laterstep-release.pub > "$signers"
  ssh-keygen -Y verify -f "$signers" -I NBE03xxx -n laterstep-release -s SHA256SUMS.sig < SHA256SUMS
  test "$(sha256sum LaterStep.tar.gz)" = "$(cat SHA256SUMS)"
  sha256sum --strict -c SHA256SUMS
)
```

## 配布者の手順

1. 所有者が配布専用の Ed25519 鍵をパスフレーズ付きで作成する。ログイン用の鍵は流用しない。秘密鍵は作業ツリーと CI の外で管理し、指紋を別経路で確認できるようにする。
2. CI に通ったコミットのツリーと[検査したソース](source-release.md)が一致することを確認する。版とコミット、アーカイブのハッシュを一緒に記録する。
3. 本番署名の承認後に、鍵のパスを環境変数 `RELEASE_KEY` に指定し、検査したアーカイブのディレクトリで以下を実行する。

```sh
sha256sum --strict -c SHA256SUMS &&
  cp "${RELEASE_KEY:?}.pub" laterstep-release.pub &&
  ssh-keygen -Y sign -f "$RELEASE_KEY" -n laterstep-release SHA256SUMS
```

4. 別のディレクトリへアーカイブ、一覧、署名、公開鍵の4点だけをコピーして上の検証を繰り返す。再生成したアーカイブは再検査・再署名する。テスト鍵やテスト署名は配布しない。

## 公開鍵の指紋の継続案内

第30-9段階は、ベータ公開後も続ける運用です。試用を案内するときや利用者から照会を受けたときに、配布者本人と確認できる既存の連絡手段で、対象の版、鍵の種類、SHA256 指紋の全文と検証手順を伝えます。全利用者への一斉連絡や、専用サイトの新設は不要です。

- 知人には以前から使っているメールやメッセージで案内します。広く案内する場合は、利用者が配布者のものと確認でき、GitHub と独立して管理する媒体を選びます。
- 配布者はリリースごとに公開鍵の指紋を確認します。鍵を変更するときは、旧鍵を使った版と新鍵を使う最初の版、変更理由、旧鍵の扱いを別経路でも案内します。秘密鍵やパスフレーズは共有しません。
- 利用者は上記の検証手順で指紋の全文を照合します。同じダウンロード先の情報だけでは配布者の本人確認はできません。独立した確認手段がない場合や不一致の場合は展開・導入を保留してください。
