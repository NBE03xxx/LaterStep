#!/bin/bash
# Stage 64-4. Interactive client for the dedicated VM only.
set -euo pipefail
set +x
ulimit -c 0
cd "$(dirname "$0")/.."
[[ $# == 1 && $1 =~ ^[a-zA-Z0-9_]+@[a-zA-Z0-9_.-]+$ && -t 0 ]] || {
    echo 'Usage: bash scripts/rdp-vm-client.sh user@vm' >&2
    exit 2
}
client=$(command -v xfreerdp || true)
libs=${LD_LIBRARY_PATH:-}
if [[ -x target/phase60/root/usr/bin/xfreerdp ]]; then
    client=target/phase60/root/usr/bin/xfreerdp
    libs=$PWD/target/phase60/root/usr/lib/x86_64-linux-gnu
fi
[[ -x $client ]] || { echo 'FreeRDP 3 required' >&2; exit 1; }
# Use the existing trusted SSH identity. Only read the public certificate.
coproc TUNNEL { exec ssh -T -o BatchMode=yes -o StrictHostKeyChecking=yes -o ExitOnForwardFailure=yes -o ConnectTimeout=8 -o ServerAliveInterval=5 -o ServerAliveCountMax=3 -o ControlPath=none -L 127.0.0.1:44389:127.0.0.1:43389 "$1" '
    set -eu
    fingerprint() {
        set -- /run/user/$(id -u)/laterstep-rdp-*/*/cert.pem
        test "$#" = 1 && test -f "$1" || exit 1
        openssl x509 -in "$1" -noout -sha256 -fingerprint
    }
    fingerprint
    read -r request
    test "$request" = check
    fingerprint
    exec cat >/dev/null
'; }
pid=$TUNNEL_PID
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true' EXIT
read -rt 15 -u "${TUNNEL[0]}" line || { echo 'VM の待受と SSH 接続を確認してください。'; exit 1; }
hash=${line#*=}
hash=${hash//:/}
[[ $hash =~ ^[A-F0-9]{64}$ ]]
printf 'VM の SHA256 と2行とも一致した場合だけ入力してください。\n%s\n%s\n' "${hash:0:32}" "${hash:32}"
while true; do
    IFS= read -rs -p '今回のパスワード（非表示、空のまま Enter で中止）: ' secret || exit 1
    echo
    [[ -n $secret ]] || exit 1
    [[ $secret =~ ^[0-9a-f]{20}$ ]] && break
    echo '未送信です。半角の数字と小文字 a～f で20文字を入力してください。'
done
# Recheck the public certificate on the same SSH channel before sending anything.
if ! kill -0 "$pid" 2>/dev/null || ! echo check >&"${TUNNEL[1]}" ||
   ! read -rt 10 -u "${TUNNEL[0]}" current || [[ $current != "$line" ]]; then
    echo '待受が終了・変更されたか、SSH が切断されました。未送信です。最初からやり直してください。'
    exit 1
fi
echo '接続を開始します。VM に許可画面が出たら30秒以内に選んでください。'
# Never echo raw FreeRDP logs. Only expose known diagnostic categories.
diagnose() {
    local msg
    while IFS= read -r msg; do
        case $msg in
            *ERRCONNECT_AUTHENTICATION_FAILED*|*ERRCONNECT_LOGON_FAILURE*) echo '認証失敗 (NLA)' ;;
            *ERRCONNECT_TLS_CONNECT_FAILED*) echo 'TLS 接続失敗' ;;
            *ERRCONNECT_CONNECT_TRANSPORT_FAILED*) echo '通信が切断されました' ;;
            *ERRCONNECT_CONNECT_FAILED*) echo 'RDP 接続失敗' ;;
            *ERRCONNECT_DNS_NAME_NOT_FOUND*) echo '接続先を解決できません' ;;
            *ERRCONNECT_SECURITY_NEGO_CONNECT_FAILED*) echo 'RDP セキュリティ設定の交渉失敗' ;;
        esac
    done
}
printf '%s\n' /v:127.0.0.1:44389 /u:laterstep "/p:$secret" "/cert:fingerprint:sha256:${hash,,}" /size:1280x800 /t:LaterStep-RDP-TEST -clipboard /audio-mode:none /sec:nla -gfx /log-level:ERROR |
    LD_LIBRARY_PATH=$libs "$client" /args-from:stdin 2>&1 | diagnose ||
    { code=${PIPESTATUS[1]}; echo "FreeRDP exit $code"; exit "$code"; }
