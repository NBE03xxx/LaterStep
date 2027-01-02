# 第10段階　配布と導入環境

対象は Ubuntu 26.04 の GDM を備えた PC。まずローカル試験用の Debian パッケージを整備する。一般公開の時期と移行先は所有者が決める。

1. 新規環境。Ubuntu のパッケージ一覧と空の導入済み一覧から依存関係を解決する。実際の新規 OS での起動とは区別する。
2. 導入・更新・削除。独立した dpkg 管理領域で旧版、新版、削除、再導入を確認する。既存セッションと個人設定を保持する。
3. 依存関係。本体の共有ライブラリを検出し、動的に読み込むライブラリと外部コマンドを補う。機能別の追加パッケージを案内する。
4. マニュアル。ログイン、基本操作、障害時の戻り方、更新と削除を同梱する。
5. 多言語化。ログイン画面、起動時の案内、手引きと導入確認から日本語・英語に対応する。デスクトップ本体の翻訳は別途進める。
6. 安全性。パッケージの所有者、権限、配置先、管理スクリプトの有無を点検する。試験で実機のサービスや設定を変更しない。
7. ライセンス。LaterStep と Smithay の表示を保ち、ビルドに使った Rust の依存関係と取得できたライセンス文書を一覧にする。不足分を公開前に確認する。
8. バージョン。Cargo の版番号を基準にローカル試験版を識別し、更新順、同一条件での再作成とチェックサムを検証する。

ローカル試験後は[第11〜17段階](release-plan.md)でソースと配布物を個別に点検する。

[同梱ヘルプ](help.md)は `/usr/share/doc/laterstep-session/help.html` に配置する。`/usr/bin/laterstep-help` から既定ブラウザーで開く。アプリ一覧の `org.laterstep.Help.desktop` は LaterStep でのみ表示する。

## Ubuntu 26.04 への導入

GDM と既存の Ubuntu セッションを残して、LaterStep を選択肢に追加する。Ubuntu のパッケージ一覧に universe を含める。手元で作成したパッケージを使い、以下はプロジェクトのルートで実行する。ビルド済みなら Rust は不要。

```sh
(cd target && sha256sum -c laterstep-session.deb.sha256)
apt-get -s install ./target/laterstep-session.deb
sudo apt install ./target/laterstep-session.deb
laterstep-check
```

新規導入では推奨パッケージも導入すると日本語フォント、IBus、Mozc とトレイ用のライブラリがそろう。導入済みの環境で更新対象を絞る場合は [GDM の手順](gdm.md#導入)を使う。認証には swaylock を必須にしている。音量・ネットワーク・Bluetooth などは[機能別の依存関係](integration.md#ubuntuで利用するパッケージ)を参照。

`laterstep-check` は一般ユーザーで実行し、パッケージの登録とファイルの整合性、GDM の起動項目、実行権限、認証に必要なファイルを確認する。必須項目の失敗は終了値1。任意項目は未導入でも終了値0。実際の認証や機器の操作は行わない。英語表示は `LC_ALL=C laterstep-check`。導入後に読める手引きは以下の2件。

- [日本語](quickstart.ja.md) は `/usr/share/doc/laterstep-session/quickstart.ja.md`
- [English](quickstart.en.md) は `/usr/share/doc/laterstep-session/quickstart.en.md`

[新規 Ubuntu での導入試験](clean-install.md)では、導入前から表示中の GDM に歯車が現れない場合があった。利用者を選んでも LaterStep を選べず、`laterstep-check` の必須項目に問題がない場合は、作業を保存して再起動し、改めて確認する。

[更新前の退避と旧版への復旧](update.md)には、旧版との一致確認、更新、必要時の復元予約の手順をまとめた。

### 更新後の実機確認

1. 更新前に手元の旧版 deb を保管する。更新直後に `laterstep-check` と `dpkg-query -W laterstep-session` を実行する。起動中のプロセスはそのままなので、次のログインから新しい本体が動く。
2. 作業を保存してログアウトし、GDM に Ubuntu と LaterStep が残っていることを確認する。LaterStep にログインし、Dock・Clip・背景・ワークスペース設定が保持されていることを確認する。
3. ターミナルとエディターを開き、日本語の変換・確定、デスクトップ設定の表示を確認する。作業を保存してログアウトし、GDM から再度ログインする。通常の更新確認に削除や電源操作は必要ない。
4. 起動に失敗した場合は GDM で Ubuntu を選び、[セッションログ](gdm.md)と `laterstep-check` の結果を確認する。必要なら Ubuntu から `sudo apt remove laterstep-session` で登録を解除する。旧版に戻す場合は保存した旧版の場所を指定し、`sudo apt install --allow-downgrades ./previous.deb` の変更対象を確認する。個人設定は自動的には以前の内容に戻らない。

## 作成と受け入れ試験

[ビルド環境](integration.md#物理出力の直接制御とホットプラグ)に加え、dpkg-dev、desktop-file-utils、Python 3.11 以上、gzip を用意する。直接リンクするライブラリはビルド機に Ubuntu のパッケージとして導入し、dpkg-shlibdeps が最低版を取得できるようにする。試験には fakeroot、Ubuntu の標準の ubuntu.sources と更新済みの APT 一覧が必要。仮想起動には [Weston と GTK 4](stability.md#再現手順)を使う。

```bash
# 旧版があれば先に別名で保管する。初回はこの行を省く。
cp target/laterstep-session.deb target/previous.deb
bash scripts/build-session.sh
# 初回は末尾の引数を省く。試験対象は自分で作成した deb に限る。
bash scripts/test-session-package.sh target/previous.deb
bash scripts/stability-run.sh package 5
```

パッケージ試験は sudo を使わず、一時ルートを明示した dpkg と fakeroot で実行する。依存パッケージはホストの登録情報だけを複製し、認証用ファイルと Xwayland は一時ルートへコピーする。既存のセッションと個人設定には確認用ファイルを使う。APT の空の登録一覧での解決、隔離領域でのパッケージ操作、仮想画面での起動を別々に判定する。実際の新規 Ubuntu への導入と GDM のログインは別の試験である。

### 版番号と内容の確認

- `Cargo.toml` の `0.1.0-beta.1` は Debian 用に `0.1.0~preview.beta.1` とし、旧 `0.1.0~local…` より新しく正式版より前になるようにする。RC は `0.1.0~preview.rc.1`、正式版の手元ビルドは `0.1.0~stable` とし、RC より新しく、配布用の `0.1.0` より前に並べる。手元ビルドの末尾に `~localYYYYMMDDhhmmss`（UTC）を付ける。例として `0.1.0~local20261220011928` は同じ系列の古い試験版より新しく、`0.1.0` より前になる。異なる内容に同じ版を再使用しない。
- 同じ入力・ツールチェーンで同一版を再作成する場合に限り、環境変数 `SOURCE_DATE_EPOCH` に同じ UNIX 秒を指定する。ビルド時にホームとソースの絶対パスを置き換える。
- SHA-256 は手元のファイルの照合用で、配布元の認証は行わない。パッケージのファイル一覧、権限、管理スクリプトの不在、導入後の変更検出を試験する。自動的なサービスの再起動は行わない。
- `/usr/share/doc/laterstep-session/` に LaterStep の copyright、Smithay-MIT.txt、Rust のビルド用依存を含む dependencies.txt.gz を同梱する。追加取得した文書と参照先は [sources.txt](../third_party/cargo/sources.txt) に記録した。更新時は `zgrep ' REVIEW$' /usr/share/doc/laterstep-session/dependencies.txt.gz` を確認する。

### 2026年12月20日の検証結果

Ubuntu 26.04.1、amd64、試験版 `0.1.0~local20261220011928`。

| 試験 | 結果 |
|---|---|
| 空の導入済み一覧での APT 解決 | 推奨なし341件、推奨あり452件。いずれも本体を含む |
| 既存PCでの更新予測 | 推奨なしで本体のみ更新、追加・削除0件 |
| 隔離した dpkg 操作 | 旧版からの更新、手引きの変更検出、修復、削除、再導入、完全削除が成功。別セッションと設定を保持 |
| 本体と表示 | 共有ライブラリの未解決なし。deb から展開した本体に GTK 4 が接続し、仮想画面1280×800、等倍を確認 |
| 再作成 | 同じビルド環境と SOURCE_DATE_EPOCH で2回作成し、deb の全バイトが一致 |
| ライセンス資料 | Rust の依存172件中167件で文書を収集。残る5件は MIT 表記があるが、使用リビジョンに独立したライセンス文書を確認できなかった |

公開前の確認事項は drm-fourcc、libseat、libseat-sys、pixman、pixman-sys の表示内容、依存全体の再配布条件、新規 OS での導入・起動、デスクトップ本体の翻訳、配布元の認証と公開版番号の決定。今回の試験版は LAN 内での検証用とする。

### 第11段階の追加点検

[公開前の点検記録](publication-audit.md)と[依存関係一覧](cargo-audit.tsv)に、Ubuntu 用172件と構成外103件を区別して記録した。試験版 `0.1.0~local20261220041310` では下位フォルダーの表示、プロトコルの権利表示、option-ext のソースを追加した。隔離した更新・修復・削除・再導入試験と同梱文書の照合に合格。実機の更新は不要。使用版の表示確認が残る5件は REVIEW のまま維持した。

## 管理者認証の同梱

Ubuntu 26.04 amd64 のビルドでは、APT の `/etc/apt/sources.list.d/ubuntu.sources` を使って `mate-polkit` を取得する。ネットワークと universe が必要。システムの APT 一覧を更新してからビルドする。共通の XDG 登録を含む mate-polkit-common は追加しない。認証用の実行ファイルは未変更のまま `/usr/libexec/laterstep/polkit-mate-authentication-agent-1` に配置する。polkitd と共有ライブラリは OS 側を利用する。出典・版と元の deb のハッシュは同梱の mate-polkit.source、表示文書は mate-polkit.copyright を参照。

**保守上の注意**　専用コピーは mate-polkit の更新に自動追従しない。修正版が提供されたら APT の一覧を更新し、LaterStep を再ビルド・更新して再ログインする。共通の翻訳カタログがない環境では認証画面の一部が英語で表示される場合がある。既存の認証エージェントや GNOME の自動起動設定を上書きしない。

更新後、LaterStep 内の通常の端末で `bash scripts/check-auth.sh` を実行する。1回目はキャンセル、2回目は認証ダイアログ内だけで認証する。終了値は順に3と0を期待する。pkcheck で認証の可否を照会するだけで、管理者権限で別のプログラムを起動しない。端末やチャットには認証用パスワードを入力しない。

## 報告用の環境情報

開発版の `laterstep-check --report` は[不具合報告用の概要](beta-operations.md)を端末に表示します。通常の `laterstep-check` は従来どおり導入状態を検査します。

## 第47段階　deb の配布試験

[表示資料の再調査](license-review.md#第47段階の再調査)と[試験結果](validation.md#第47段階の導入試験)を参照。公開する版番号や配布ファイル名は未確定。既存のソース配布物と署名はそのまま維持する。

### 試験用の配布セットを作る

Ubuntu 26.04 amd64 上で以下のスクリプトを実行する。作成した再構築資料を一時領域に展開し、内部で `scripts/build-session.sh` と `scripts/test-session-package.sh` を実行する。Rust 依存はオフラインで解決し、MATE の取得時には Ubuntu のリポジトリを使用する。入力フォルダーには Ubuntu resolute の署名済み InRelease と、その universe にある source/Sources.xz、binary-amd64/Packages.xz をファイル名だけで置く。同じ索引の mate-polkit 1.26.1-6 の amd64 deb と[対応ソース3点](license-review.md#認証エージェント)も置く。

```bash
bash scripts/deb-rehearsal.sh "$inputs" target/deb-test
```

出力先は未作成のディレクトリを指定する。ローカル版の deb、LaterStep-rebuild.tar.xz、MATE の対応ソース3点、SHA256SUMS と試験署名、TEST-ONLY.pub を作成する。試験専用の名前空間は `laterstep-test`。一時秘密鍵は終了時に破棄し、本番鍵を使用しない。MATE の版が変わった場合は表示、依存、ソースを再点検してからスクリプトを更新する。この試験用セットは一般配布しない。

### 再構築資料の検査

履歴を除いた点検済みの候補を専用 Git 作業ツリーに登録し、同じツリーから deb と資料を作る。未登録や未ステージの変更を残さない。Cargo の crates.io キャッシュと索引を使用する。作成時には固定275件の索引と監査表を照合し、KMS 用172件の原本を SHA-256 で検査する。[依存ソース最終点検](license-review.md#第47段階の依存ソース最終点検)に従い166件を原本で、6件を必要なファイルだけに絞って収める。作業履歴、秘密鍵、開発指針や他環境向け103件のクレート本体は含めない。

自分で作成した試験セットに限り、生成時に確認した試験鍵の指紋を次の第2引数に渡す。受け取ったセット内の公開鍵だけから信頼を判断しない。

```bash
bash scripts/test-rebuild.sh target/deb-test "$test_fingerprint"
```

署名と5点のハッシュを確認し、空の Cargo 環境で[再構築と XML 変更](rebuild.md)を試す。元の実行ファイルとのバイト比較と変更後の再リンクを別々に評価する。動作中のセッションにはインストールしない。[生成コードの配布方針](license-review.md#plasma-の生成コードと再リンク)も参照。

### 配布開始時の案内案

日英の導入ガイドには配布開始時に、対象 Ubuntu・CPU、ダウンロード先、署名と個別ファイルの検証、インストール、GDM での選択の順に掲載する。公開用の検証手順では署名者、名前空間、確認済みの鍵の指紋、対象の版とファイル名を固定する。既存のソース専用の照合コマンドは流用しない。

- 日本語案。配布ページから対象の deb を含む署名付きセットを入手し、署名とチェックサムを確認します。確認した deb のあるフォルダーで `sudo apt install ./ファイル名.deb` を実行し、`laterstep-check` で確認します。ログアウトし、ログイン画面の歯車から LaterStep を選びます。
- English draft. Download the signed set for your Ubuntu release and architecture. Verify the signature and checksums. In the download folder, run `sudo apt install ./filename.deb` with the verified file name, then run `laterstep-check`. Sign out and choose LaterStep from the gear menu on the login screen.

配布用のファイル名は公開時に実物と一致させる。ダウンロードした deb の更新時も同じ検証を行う。以前の deb と設定を保管し、[復旧手順](update.md)を案内する。

### 新規環境での再リンク試験

新規 Ubuntu 26.04 amd64 に [ビルド用パッケージ](gdm.md#導入)、xz-utils と openssh-client を導入する。LaterStep や既存の Cargo キャッシュを持ち込まない。開発機で作成した試験セット8点を bundle ディレクトリに、点検済みの `scripts/test-rebuild.sh` を scripts ディレクトリに置き、読み取り専用媒体で渡す。試験鍵の指紋は作成時に別途控える。

仮想 NIC を切断し、経路の消失を確認する。媒体内の両ディレクトリを新しい作業フォルダーにコピーし、一般ユーザーで実行する。

```bash
test -z "$(ip route show default)" &&
test ! -e "$HOME/.cargo" &&
test ! -e target &&
bash scripts/test-rebuild.sh bundle "$test_fingerprint"
```

署名検証、通常ビルド、元の本体との比較、Plasma の変更と再リンクの結果を記録する。別のコンパイラーを使った場合は版も記録する。変更後の試験用要求は実運用のプロトコルに追加しない。

### 0.2.0 の配布候補を固定する手順

[公開候補の準備](source-release.md)で作った専用の LaterStep ツリーで、通常の試験用セット作成コマンドの末尾に `--candidate` を加える。再構築資料に含まれる Cargo.toml の正式版番号を deb に適用する。引数を付けない通常ビルドは従来どおりローカル版になる。配布候補と手元ビルドのチェックサムは別に扱う。

試験署名の対象は deb、再構築資料、MATE 対応ソース3点。試験鍵での確認後、同じツリーの作成に使った LaterStep.tar.gz を先頭に加え、[検証手順](install-0.2.0.md)と同じ順で6点を新しい一覧に記録する。旧版用の単一ファイルの一覧や試験用の鍵・署名を使わない。署名前後に全ファイルを照合し、別環境で指紋・署名・ハッシュを検証する。リリース時にこの6点と一覧、署名、公開鍵の合計9点を一緒に提供する。

## 0.2.4 開発版の更新経路

設定画面が起動する `laterstep-update upgrade` は一般権限で再照会、取得、署名と deb の検査、APT のシミュレーションと退避を行う。対象は同じ 0.2 系・amd64 の新しい正式版に限る。手動の確定後に既存の認証エージェントを使用する。共通の認証規則は追加しない。

認証側には版番号と長さ付きの4ファイルを渡す。利用者のファイルパスを引数にせず、管理者所有の一時領域で固定鍵、署名、deb のハッシュとメタデータ、導入版、変更予定を再検査する。履歴は更新後の検査が通った場合に記録する。旧版と設定を保存した後に認証を取り消すと、退避フォルダーは残る。[試験範囲](validation.md#第50段階ログイン時の確認と手動更新024-開発版)を参照。

## 第58段階　Ubuntu 版と Debian 版の配布案

[0.3.0 の配布予行と判定手順](phase58.md)に両 OS の検査結果と残作業をまとめた。

2026年12月31日に[第57段階の総合検証](phase57.md#第57段階の最終判定)に合格した。[配布範囲と版を確定した](phase58.md#第58段階の残作業)。第59段階の機能は今回の候補に加えない。

### 選択肢

| 案 | 利用者の導入・更新 | 継続して必要な検証 | 判断 |
|---|---|---|---|
| 両 OS に正式版を同時提供 | どちらも deb から導入し、設定画面から更新 | 両方の新規導入・更新・復旧、署名と再構築、実機互換性 | Debian の更新経路が未整備のため保留 |
| Ubuntu 正式版と Debian 試験版を同時提供 | Debian は手動で導入・更新 | 試験版も対応ソースと再構築、署名、手動更新・復旧の確認が必要 | Debian 側の準備が Ubuntu の公開日にも影響する |
| Ubuntu 正式版を先行し、Debian は段階的に提供 | Ubuntu の更新操作を維持。Debian は当面ソースからの試験を案内 | OS ごとに候補を固定し、独立に合否を判定 | 推奨。Debian の課題を解決してから試験用 deb を判断 |

### Ubuntu 26.04 amd64・GDM

- 0.3.0 の正式な deb は Ubuntu 用を先行する。従来の配布9点を維持し、`laterstep-session_0.3.0_amd64.deb` と `SHA256SUMS` のファイル名を変えない。0.2.10 の利用者が設定画面から移行できるようにする。0.2.10 の配布物は旧版の退避に必要なので維持する。
- 第57段階の試験番号と使い捨て鍵を引き継がない。8時間試験の判定後、候補の版と内容を固定して CI、新規導入、移行と復旧を再確認する。本番署名後に独立した環境で検証し、公開承認を待つ。

### Debian 13 amd64・GDM

- [Debian の検証](debian13.md)で基本動作を確認し、開発ツールのない VM でも導入できた。正式サポートの判断には、配布候補での更新・復旧の再確認、実機での描画と電源管理、継続的な検証環境が残る。Ubuntu 版の PVE 試験を Debian 版の長時間試験に算入しない。
- 当面は開発ツリーの `--debian13` によるローカルビルドを対象とする。試験用 deb の提供前に、Debian 由来の mate-polkit の対応ソース、権利表示、固定依存と再構築資料をそろえ、別 VM で再構築・照合する。日英の案内に対象 OS、手動更新、退避と復旧、既知の制約を記載する。
- 試験提供時は専用のプレリリースを第一候補とする。Ubuntu の最新正式版と既存の署名一覧を維持し、Debian 用の一覧と署名を独立させる。版は将来の正式版より前に並ぶ試験番号と `+deb13` を組み合わせ、ファイル名とパッケージ内部の版を一致させる。現在のローカルビルドをそのまま配布しない。
- 正式提供前に、Debian 側で対象版の検出、取得、署名照合、管理者権限での再検査、退避、復旧の全経路を実装・検証する。現在の更新機能は Ubuntu 専用。APT にファイルを直接渡す場合は LaterStep の OS 検査が働かないため、案内の先頭で OS を区別する。

### 旧版の更新処理との互換性

公開版 0.2.10 の deb から取り出した更新処理と開発版の `stage` を、一時ディレクトリ内で使い捨て鍵に切り替えて比較した。ネットワーク取得や導入を伴わない一覧選択の試験。Debian のファイル名は仮の例で、内容は第57段階のローカル版のまま使用した。

| 試験用の署名一覧 | 公開版 0.2.10 | 開発版 |
|---|---|---|
| Ubuntu の従来名と Debian の `0.3.0+deb13` 名を併記 | Ubuntu のみ選択 | Ubuntu のみ選択 |
| Debian 名だけを記載 | 対象なしで停止 | 対象なしで停止 |
| Debian のローカル版を Ubuntu 名で記載 | 内部版の不一致で停止 | OS 不一致で停止 |

0.2.10 は対象 OS 欄を検査しない。最後の結果は内部版が違ったためで、同じ内部版の誤配布を防ぐ根拠にはならない。配布前にはファイル名、内部版、対象 OS 欄、アーキテクチャを同時に照合する。

### Debian 13 の試験サポート

2026年12月30日、Ubuntu 26.04 LTS amd64 は正式サポート、Debian 13 amd64 は試験サポートと決定した。2027年1月2日に[Debian 実機の構成と当面の用途](debian13.md#debian-実機の当面の活用)を確認した。ソースによる試験サポートを継続し、[Ubuntu 版のリモートログインの開発・安定化後](release-plan.md#ubuntu-版と-debian-版の開発順序)に Debian 版の本格開発を進める。

正式サポートへの移行は、Debian 版で GPU 描画、スリープと復帰を含む電源管理、周辺機器、導入・更新・復旧を実機で確認し、継続して試験できる段階で再判定する。期限や目標バージョンは設けない。

Debian 版は VM で検証した範囲と未確認の実機項目を日英の案内に明記し、利用者の報告を検証に役立てる。Ubuntu 版と同じ製品版番号を使う場合もパッケージと署名一覧を区別する。毎回の同時提供は求めず、検証できた版から提供を判断する。試験サポートの決定に deb の公開承認は含まない。

[Debian 版の再配布条件](license-review.md#第58段階debian-13-の再配布条件)を確認した。追加表示と[再構築資料](rebuild-debian.md)を整備し、[別 VM での再リンクと試験用9点の検証](license-review.md#第58段階の再構築と配布予行)まで完了した。初回は本体に差があった。今回の[追加検証](phase58.md#再構築した本体の差)では X11 関連の検出条件をそろえ、別 VM で再構築した本体の完全一致を確認した。試験用 deb の配布は保留する。

[Debian の手動更新・復旧試験](debian13.md#第58段階の更新と復旧)を実施し、ローカル版向けの[日本語](install-debian.md)・[英語](install-debian.en.md)の導入ガイドを整備した。試験配布時は対象版の配布先、署名と6点の照合手順を追加し、配布物から再検証する。
