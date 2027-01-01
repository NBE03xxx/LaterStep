#!/bin/bash
# Show only the manual server. All synthetic input stays on the Xvfb client.
set -euo pipefail
cd "$(dirname "$0")/.."
ulimit -c 0
export LATERSTEP_TEST_HOST_SOCKET=${WAYLAND_DISPLAY:-wayland-0}
if [[ $LATERSTEP_TEST_HOST_SOCKET != /* ]]; then
    LATERSTEP_TEST_HOST_SOCKET=$XDG_RUNTIME_DIR/$LATERSTEP_TEST_HOST_SOCKET
fi
if [[ ! -S $LATERSTEP_TEST_HOST_SOCKET ]]; then
    echo '接続先の画面が見つかりません。LaterStep の端末から実行してください。' >&2
    exit 1
fi
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS
if [[ -x target/phase60/root/usr/bin/xfreerdp ]]; then
    export PATH=$PWD/target/phase60/root/usr/bin:$PATH
    export LD_LIBRARY_PATH=$PWD/target/phase60/root/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
fi
export LATERSTEP_XVFB_TEST=pair
echo '遠隔操作の試験画面を準備しています…'
# timeout runs its child in a background process group. Keep xvfb-run's
# stty probe off the controlling terminal so it cannot suspend the test.
timeout -k 5 300 xvfb-run -a -s "-noreset -screen 0 1280x800x24 -nolisten tcp" /usr/bin/python3 tests/remote/rdp.py </dev/null
