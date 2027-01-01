#!/bin/bash
# T16 only. Read power counters without opening the Bluetooth controller.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
device=/sys/bus/usb/devices/3-5.1
[[ $(<"$device/idVendor") == 0e8d && $(<"$device/idProduct") == e025 ]] ||
    { echo "対象の Bluetooth 機器を確認できません。"; exit 1; }
case "${XDG_CURRENT_DESKTOP:-}" in
    *GNOME*) desktop=gnome ;;
    *LaterStep*|*laterstep*) desktop=laterstep ;;
    *) echo "通常の Ubuntu または LaterStep の端末から実行してください。"; exit 1 ;;
esac
snapshot() {
    echo "$1 $(date -Is) desktop=$desktop kernel=$(uname -r)"
    for name in control autosuspend_delay_ms runtime_status runtime_active_time runtime_suspended_time wakeup; do
        if [[ -r $device/power/$name ]]; then
            echo "$name=$(<"$device/power/$name")"
        else
            echo "$name=unavailable"
        fi
    done
    echo "ac=$(</sys/class/power_supply/AC/online)"
}
if [[ ${1:-} == --check ]]; then snapshot check; exit 0; fi
mkdir -p target/physical
log=$(mktemp "target/physical/bluetooth-$desktop.XXXXXXXX.log")
echo "Log: $log"
snapshot before | tee -a "$log"
echo "作業を保存し、ふたを閉じてください。スリープ開始から約30秒後に開き、復帰後に解除してください。"
python3 - <<'PYTHON'
import time

def offset():
    return time.clock_gettime(time.CLOCK_BOOTTIME) - time.monotonic()

start = offset()
for _ in range(240):
    time.sleep(1)
    if offset() - start > .5:
        break
else:
    raise SystemExit("スリープを検出できませんでした。")
PYTHON
snapshot after | tee -a "$log"
sleep 10
snapshot settled | tee -a "$log"
echo "DONE"
