# Windows での確認表

[第62段階](phase62.md)の最後に行う。先に Ubuntu から接続を確認する。Windows 11 Pro VM を SPICE で操作する場合は手元の PC の再起動は不要。マルチブートで試す場合は対象 VM、SSH のホスト鍵指紋、起動コマンドを記入した手元用の表を撮影する。VM は起動したままにし、手元の作業を保存して Windows に再起動する。パスワードは撮影しない。

| 順 | 操作 |
|---|---|
| 1 | ブラウザーで PVE の試験 VM のコンソールを開いてロックを解除する。 |
| 2 | PowerShell で `ssh -o ExitOnForwardFailure=yes -L 127.0.0.1:43389:127.0.0.1:43389 ユーザー@VM` を実行する。転送に失敗したら中止する。初回のホスト鍵は手元の表と照合する。 |
| 3 | 接続先で試験用スクリプトを起動し、PVE の試験窓で「Start listening」を押す。PowerShell は閉じない。 |
| 4 | Win＋R で `mstsc /v:127.0.0.1:43389 /w:1280 /h:800 /prompt` を実行する。[資格情報の入力](https://learn.microsoft.com/ja-jp/windows-server/administration/windows-commands/mstsc)で別のアカウントが選ばれていたら切り替える。ユーザーは `laterstep`、パスワードは端末に表示された今回限りのもの。資格情報は保存しない。証明書の警告時は SSH 端末の SHA256 と照合する。確認できなければ中止する。 |
| 5 | Windows に許可待ちの案内が出たら、すぐに PVE の Ubuntu 試験窓に戻り、確認表示から30秒以内に Alt＋Shift＋R。Windows の RDP 画面で青い部分をクリックし、オレンジになったら A キーを押す。緑の PASS が出たら PVE の試験窓内をクリックして切断する。 |

SSH を終了し、成功または止まった番号を報告する。再接続は③からやり直す。手元の PC と VM を区別し、VM の一時ディレクトリが消えた場合は再配置する。

証明書の SHA256 が表示されない場合は、証明書の詳細から DER 形式でダウンロードフォルダーに `rdp.cer` として保存し、別の PowerShell で `Get-FileHash ~\Downloads\rdp.cer` を実行する。SSH 端末の Certificate SHA256 とコロン・大文字小文字を除く全桁を比較する。以前の証明書は再利用しない。証明書のインストールや警告の恒久的な無効化は不要。

失敗時は「詳細の表示」でエラーコードと拡張エラーコードを控える。資格情報の入力、証明書の表示、PVE の許可画面のどこまで進んだかも伝える。端末の写真やパスワードは送らない。

Windows VM を SPICE で操作する場合は、手元の PC を再起動せず、Windows の別の PowerShell から mstsc を起動できる。名前で接続する比較試験には `mstsc /v:localhost:43389 /prompt` を使う。証明書を再度保存するときは、前回と異なるファイル名を指定し、Get-FileHash の引数も合わせる。端末の SHA256 はコロンなしで表示する。試験経過は接続先に残るため、端末の画面写真は不要。

接続中に SSH 端末に「Waiting up to … for one reconnect」と表示された場合は、試験窓と SSH を閉じず、Windows の接続結果を待つ。最初の接続から通算180秒以内、再待受は最長90秒。自動で接続が再開した場合も証明書の照合と現地許可を省略しない。失敗時は「Reconnecting」、または「RDP wait expired」のどちらが出たかと、Windows のエラーコード、拡張コード、UTC の時刻を控える。
