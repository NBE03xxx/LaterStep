#!/bin/bash
# Real authentication only on a dedicated VT. Never read credentials in this script.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
mode=${1:-lock}
case "$mode" in
    lock|share|share-lid|sleep|auto|lid|away|center|repeat) ;;
    *) echo "usage: $0 lock|share|share-lid|sleep|auto|lid|away|center|repeat"; exit 2 ;;
esac
[[ $(tty) =~ ^/dev/tty[0-9]+$ && -z ${DISPLAY-}${WAYLAND_DISPLAY-} && $EUID != 0 ]] ||
    { echo "Run as a regular user on a text VT (Ctrl+Alt+F3)."; exit 1; }
binary=target/release/laterstep
if [[ $mode == share-lid ]]; then binary=target/phase649/laterstep; fi
[[ -x /usr/bin/swaylock && -r /etc/pam.d/swaylock && -x $binary ]] ||
    { echo "Missing $binary, swaylock or its PAM policy"; exit 1; }
lib=$PWD/target/kms-deps/usr/lib/x86_64-linux-gnu
if [[ -f $lib/libseat.so.1 ]]; then export LD_LIBRARY_PATH="$lib"; fi
mkdir -p target/physical
log=$(mktemp "target/physical/session-$mode.XXXXXXXX.log")
work=$(mktemp -d)
pids=()
# shellcheck disable=SC2329
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait || true
    rm -rf -- "$work"
}
trap cleanup EXIT
export XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
export XKB_DEFAULT_LAYOUT=${XKB_DEFAULT_LAYOUT:-jp}
unset WAYLAND_DEBUG WAYLAND_SOCKET LATERSTEP_LATENCY RUST_LOG G_MESSAGES_DEBUG
args=(--drm)
if [[ $mode == center || $mode == repeat ]]; then
    echo "Log: $log"
    echo "Control Center > Power > Suspend. No automatic suspend."
    if [[ $mode == repeat ]]; then
        echo "Wait 5s, then suspend manually 3 times. Wait 5s after each unlock."
    fi
    echo "After the final unlock: Ctrl+Alt+Esc to exit. No timeout."
    unset LATERSTEP_STATS LATERSTEP_TRACE_MOVE
    sleep_clock() { python3 -c 'import time; print(time.clock_gettime(time.CLOCK_BOOTTIME) - time.monotonic())'; }
    before=$(sleep_clock)
else
    echo "試験 $mode / キー配列 $XKB_DEFAULT_LAYOUT / ログ $log"
    case "$mode" in
        auto) echo "手動ロック不要。起動約5秒後にスリープを要求します。" ;;
        away) echo "10秒後に通常の端末へ戻り、そちらでふたを閉じてください。試験側は手動ロック不要です。" ;;
        share-lid) echo "試験用のデスクトップが表示されたら10秒待ち、ふたを閉じてください。自動でスリープは要求しません。復帰後は認証画面で5秒待って解除してください。" ;;
        lid) echo "手動ロック不要。起動後10秒待ち、ふたを閉じてください。スリープ要求は発行しません。" ;;
        *) echo "Alt+Shift+L でロック。" ;;
    esac
    echo "解除後5秒待って Ctrl+Alt+Esc で終了。自動終了はありません。"
fi
if [[ $mode == share || $mode == share-lid ]]; then
    export PIPEWIRE_RUNTIME_DIR="$work" PIPEWIRE_REMOTE=pipewire-0
    pipewire >"$work/pw.log" 2>&1 &
    pids+=("$!")
    for _ in {1..100}; do [[ -S $work/pipewire-0 ]] && break; sleep .05; done
    [[ -S $work/pipewire-0 ]]
    args+=(--share "${LATERSTEP_TEST_OUTPUT:-eDP-1}")
elif [[ $mode == sleep || $mode == auto ]]; then
    echo "実機がスリープします。作業を保存してください。復帰後までパスワード入力は不要です。"
    read -r -p "1回スリープします。実行する場合は yes と入力してください。 " answer
    [[ $answer == yes ]] || exit 0
fi
status=0
vt=$(basename "$(tty)")
if [[ $mode == away ]]; then export XDG_VTNR="${vt#tty}"; fi
exec 3<&0
"$binary" "${args[@]}" <&3 >"$log" 2>&1 &
server=$!
if [[ $mode == repeat ]]; then
    python3 scripts/sleep-repeat.py "$server" "$log" >"$work/check" 2>&1 &
    monitor=$!
    pids+=("$monitor")
elif [[ $mode != lock && $mode != away && $mode != center ]]; then
    python3 scripts/session-monitor.py "$mode" "$server" "$log" "$vt" >"$work/check" 2>&1 &
    monitor=$!
    pids+=("$monitor")
fi
wait "$server" || status=$?
if [[ $mode != lock && $mode != away && $mode != center ]]; then
    if [[ $mode == repeat ]]; then
        wait "$monitor" || status=1
    else
        if kill -0 "$monitor" 2>/dev/null; then kill "$monitor" 2>/dev/null || true; fi
        if ! wait "$monitor"; then
            echo "monitor=incomplete" >>"$log"
            if [[ $mode == share-lid ]]; then status=1; fi
        fi
    fi
    unset 'pids[-1]'
    cat "$work/check" >>"$log"
fi
if [[ $mode == center ]]; then
    # Measure sleep without sending a second suspend request.
    awk -v start="$before" -v end="$(sleep_clock)" 'BEGIN {printf "sleep=total seconds=%.2f\n", end-start}' >>"$log"
fi
if [[ $mode == away && $status == 0 ]]; then
    if awk '
        /^sleep=prepare locked=false$/ {stage=1}
        /^sleep=inactive-vt-shielded$/ && stage==1 {stage=2}
        /^sleep=returned locked=true$/ && stage==2 {stage=3}
        /^lock=presented$/ {if(stage!=3) bad=1; stage=4}
        /^resume=ready$/ && stage==4 {stage=5}
        /^lock=unlocked$/ {if(stage!=5) bad=1; stage=6}
        END {exit bad || stage!=6}
    ' "$log"; then
        echo 'sleep=inactive-vt-pass' >>"$log"
    else
        echo 'sleep=inactive-vt-incomplete' >>"$log"
        status=1
    fi
fi
echo "exit=$status" >>"$log"
grep -E '^(lock=|lock failed:|share |sleep=|resume=|repeat=|Error|exit=)' "$log" || true
echo "$log"
exit "$status"
