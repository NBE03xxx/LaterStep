#!/bin/bash
# Start twice with the same disposable configuration to check persistence.
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-menu}
if [[ $mode == isolated ]]; then mode=${2:-menu}; fi
features=()
# Keep preview artifacts separate from release checkouts sharing target/.
build="$PWD/target/menu-preview-build"
exe="$build/debug/laterstep"
if [[ $mode == external-drm || $mode == v026-drm || $mode == trackpoint ]]; then
    [[ $(tty) =~ ^/dev/tty[0-9]+$ && -z ${DISPLAY-}${WAYLAND_DISPLAY-}${WAYLAND_SOCKET-} && $EUID != 0 ]] ||
        { echo 'Log in on a free text VT first.' >&2; exit 1; }
    lib="$PWD/target/kms-deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)"
    if [[ -f $lib/pkgconfig/libseat.pc ]]; then
        export LIBRARY_PATH="$lib" LD_LIBRARY_PATH="$lib" PKG_CONFIG_PATH="$lib/pkgconfig"
    fi
    features=(--features kms)
elif [[ -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
    echo 'Run this script in a desktop terminal.' >&2
    exit 1
fi
if [[ $mode == packages ]]; then
    features=(--features remote-session)
elif [[ $mode == power || $mode == updates ]]; then
    features=(--features power-preview)
fi
if [[ ${1:-} != isolated ]]; then
    cargo build --locked --quiet --target-dir "$build" "${features[@]}"
    exec dbus-run-session -- bash scripts/menu-preview.sh isolated "${1:-menu}"
fi
work=$(mktemp -d)
server=
mock=
stop_preview() {
    if [[ -n $server ]]; then
        kill "$server" 2>/dev/null || true
        wait "$server" || true
        server=
    fi
    if [[ -n $mock ]]; then
        kill "$mock" 2>/dev/null || true
        wait "$mock" || true
        mock=
    fi
}
trap 'stop_preview; rm -rf -- "$work"' EXIT
if [[ $mode == external || $mode == external-drm ]]; then
    base="$work/data/laterstep/dockapps"
    mkdir -p "$base"
    cp -R examples/dockapps/{eyedropper,counter} "$base/"
    rustc --edition=2021 "$base/counter/main.rs" -o "$base/counter/counter"
fi
unset LATERSTEP_SESSION LATERSTEP_TRAY IBUS_ADDRESS IBUS_ADDRESS_FILE
export XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}"
export HOME="$work" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state" GSETTINGS_BACKEND=memory
mkdir -p "$XDG_CONFIG_HOME/laterstep"
if [[ $mode == packages ]]; then
    export LATERSTEP_RDP_SESSION=1 LATERSTEP_PACKAGE_PREVIEW=1 LATERSTEP_UPDATE_DRY_RUN=1
    export LATERSTEP_LOCALE_TEST=1 LATERSTEP_LOCALE_PAGE=remote
    unset LATERSTEP_MIGRATION_PREVIEW LATERSTEP_RDP_PREVIEW LATERSTEP_REMOTE_PREVIEW
    dir="$work/LaterStep-rollback-before-0.4.5"
    mkdir -m700 "$dir"
    touch "$dir"/{laterstep-session.deb,laterstep-session.deb.sha256,settings.json,SHA256SUMS,SHA256SUMS.sig,laterstep-release.pub,laterstep-session_0.4.4_amd64.deb,laterstep-rdp_0.4.4_amd64.deb}
    echo '試験表示のみ。追加 → 更新を確認 → まとめて更新 →「LaterStep について」でパッケージを戻す → 削除。端末の Enter で終了します。'
    "$exe" >"$work/log" 2>&1 &
    server=$!
    read -r ignored || :
    if grep -q Traceback "$work/log"; then tail -n 12 "$work/log"; exit 1; fi
    exit
elif [[ $mode == external || $mode == external-drm ]]; then
    /usr/bin/python3 -I - <<'PYTHON'
exec(open("src/external_dockapp.py").read())
cfg = Path(os.environ["XDG_CONFIG_HOME"]) / "laterstep"
with (cfg / "pins").open("w") as pins, (cfg / "pin-options.ini").open("w") as options:
    print("4 org.laterstep.ControlCenter", file=pins)
    for name in ("eyedropper", "counter"):
        token, _, _, icon, _ = manifest(dockapp_root() / name)
        pin = "org.laterstep.DockApp." + name
        print("4", pin, file=pins)
        print(f"[Dock {pin}]\nOptions={token}\\n0\\n{icon}\\ntrue",file=options)
PYTHON
elif [[ $mode == cleanup ]]; then
    export LATERSTEP_UPDATE_DRY_RUN=1 LATERSTEP_LOCALE_TEST=1 LATERSTEP_LOCALE_PAGE=appearance
    /usr/bin/python3 -I tests/update_fixture.py "$work"
elif [[ $mode == updates ]]; then
    export LATERSTEP_UPDATE_PREVIEW=1 LATERSTEP_UPDATE_DRY_RUN=1 LATERSTEP_MIGRATION_PREVIEW=1
    mkdir -p "$XDG_STATE_HOME/laterstep/updates"
    echo '{"version":"0.4.0","checked":"TEST"}' >"$XDG_STATE_HOME/laterstep/updates/latest"
elif [[ $mode == drawer-auto ]]; then
    cfg="$XDG_CONFIG_HOME/laterstep"
    handle=org.laterstep.DockApp.Drawer.demo
    grid=(org.laterstep.ControlCenter org.gnome.Calendar org.gnome.Maps org.gnome.Weather org.gnome.clocks
          org.gnome.Calculator "$handle" org.gnome.Music org.gnome.Loupe org.gnome.Contacts
          org.gnome.Software org.gnome.Logs org.gnome.DiskUtility org.gnome.Characters org.gnome.SystemMonitor)
    {
        for i in "${!grid[@]}"; do
            printf '4 %s\n@dock %s %d %d\n' "${grid[i]}" "${grid[i]}" "$((i % 5))" "$((i / 5))"
        done
        for id in org.gnome.TextEditor org.gnome.Nautilus org.gnome.Ptyxis; do
            printf '4 %s\n@inside @dock %s %s\n' "$id" "$id" "$handle"
        done
    } >"$cfg/pins"
    printf '[Dock %s]\nOptions=@laterstep:drawer:true:Tools\\n0\\n\\ntrue\n' "$handle" >"$cfg/pin-options.ini"
elif [[ $mode == drawer ]]; then
    cfg="$XDG_CONFIG_HOME/laterstep"
    printf '4 org.laterstep.ControlCenter\n4 org.laterstep.DockApp.Drawer.demo\n4 org.gnome.TextEditor\n4 org.gnome.Nautilus\n4 org.laterstep.DockApp.cpu\n' >"$cfg/pins"
    printf '[Dock org.laterstep.DockApp.Drawer.demo]\nOptions=@laterstep:drawer:true:Tools\\n0\\n\\ntrue\n[Dock org.laterstep.DockApp.cpu]\nOptions=@laterstep:cpu\\n0\\n\\ntrue\n' >"$cfg/pin-options.ini"
elif [[ $mode == picker ]]; then
    cfg="$XDG_CONFIG_HOME/laterstep"
    printf '4 org.laterstep.ControlCenter\n' >"$cfg/pins"
    printf '[Background]\nDefault=solid|336699|336699|\n' >"$cfg/appearance.ini"
elif [[ $mode == dockapps || $mode == v026 || $mode == v026-drm ]]; then
    cfg="$XDG_CONFIG_HOME/laterstep"
    printf '4 org.laterstep.ControlCenter\n' >"$cfg/pins"
    kinds=(clock timer:10 cpu calendar)
    if [[ $mode != dockapps ]]; then
        export XKB_DEFAULT_LAYOUT=jp
        mkdir -p "$XDG_DATA_HOME/applications"
        printf '[Input]\nMethod=mozc\n[Desktop]\nRememberApps=true\nName1=Main\nName2=Work\n' >"$cfg/appearance.ini"
        kinds=(memory keep-awake trash)
    fi
    for kind in "${kinds[@]}"; do
        id="org.laterstep.DockApp.${kind%%:*}"
        printf '4 %s\n' "$id" >>"$cfg/pins"
        printf '[Dock %s]\nOptions=@laterstep:%s\\n0\\n\\ntrue\n' "$id" "$kind" >>"$cfg/pin-options.ini"
    done
elif [[ $mode == media || $mode == media-demo ]]; then
    export LATERSTEP_MEDIA_PREVIEW=1
    printf '4 org.laterstep.ControlCenter\n' >"$XDG_CONFIG_HOME/laterstep/pins"
    printf 'LaterStep media copy test\n' >"$HOME/LaterStep-test.txt"
elif [[ $mode == trackpoint ]]; then
    printf '4 org.laterstep.ControlCenter\n' >"$XDG_CONFIG_HOME/laterstep/pins"
    for pass in 1 2; do
        echo "TrackPoint test $pass/2. Desktop Settings > Mouse. Ctrl+Alt+Esc to finish this pass (180s timeout)."
        status=0
        timeout -k 5 180 "$exe" --drm || status=$?
        if [[ $status != 0 && $status != 124 ]]; then exit "$status"; fi
    done
    exit 0
elif [[ $2 == palette || $2 == wallpaper ]]; then
    export LATERSTEP_LOCALE_TEST=1 LATERSTEP_LOCALE_PAGE=appearance
    cat >"$XDG_CONFIG_HOME/laterstep/appearance.ini" <<'EOF'
[Appearance]
DarkPalette=custom
LightPalette=custom
DarkAccent=ffca57
LightAccent=593589
DarkPinPalette=custom
LightPinPalette=custom
EOF
    if [[ $2 == wallpaper ]]; then
        image=/usr/share/backgrounds/mendhak-Red_Acer.jpg
        [[ -f $image ]] || image="$PWD/docs/images/desktop.png"
        printf '\n[Background]\nDefault=fill|172430|426880|%s\n' "$image" >>"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    fi
else
    printf '[Appearance]\nMenuStyle=classic\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
fi
add_demo() {
    cat >"$XDG_DATA_HOME/applications/laterstep-preview.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=LaterStep Demo
Icon=utilities-terminal
Exec=/usr/bin/zenity --entry --text=LaterStep
Categories=Utility;
EOF
}
if [[ $mode == v026-drm ]]; then
    add_demo
    umask 077
    mkdir -p target/physical
    log=$(mktemp "target/physical/idle026.XXXXXXXX.log")
    printf '1,0,0,1,0,0,0\n' >"$cfg/idle.conf"
    echo "Click the monitor below RAM. Wait 70s. Click again and wait 70s. Ctrl+Alt+Esc exits. Timeout 300s."
    echo "IME: Super -> LaterStep Demo. Log: $log"
    status=0
    timeout -k 5 300 "$exe" --drm >"$work/session.log" 2>&1 || status=$?
    grep -E '^(idle=|idle display off:|output=.* renderer=)' "$work/session.log" >"$log" || true
    echo "exit=$status" >>"$log"
    cat "$log"
    if [[ $status != 0 && $status != 124 ]]; then tail -12 "$work/session.log" >&2; fi
    if [[ $status != 124 ]]; then exit "$status"; fi
    exit 0
fi
if [[ $mode == external-drm ]]; then
    umask 077
    mkdir -p target/physical
    unset LATERSTEP_SCALE LATERSTEP_SCALES
    printf '[Background]\nDefault=solid|336699|336699|\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    case ${LATERSTEP_PICKER_RENDERER:-both} in
        both) renderers=(pixman gpu) ;;
        pixman|gpu) renderers=("$LATERSTEP_PICKER_RENDERER") ;;
        *) echo 'Choose both, pixman or gpu.' >&2; exit 2 ;;
    esac
    for renderer in "${renderers[@]}"; do
        log=$(mktemp "target/physical/picker-$renderer.XXXXXXXX.log")
        echo "$renderer: click the eyedropper, then the blue background (#336699)."
        echo "Move pointer and open the right-click menu. Ctrl+Alt+Esc exits. Timeout 75s."
        status=0
        LATERSTEP_RENDERER=$renderer LATERSTEP_LATENCY=1 timeout -k 5 75 "$exe" --drm >"$log" 2>&1 || status=$?
        echo "exit=$status log=$log"
        if [[ $status != 0 && $status != 124 ]]; then tail -10 "$log"; exit "$status"; fi
        grep '^output=.* renderer=' "$log" || true
    done
    exit 0
fi
for pass in 1 2; do
    if [[ $mode == network ]]; then
        if [[ $pass == 1 ]]; then
            export LATERSTEP_NETWORK_READ_ONLY=1
        else
            unset LATERSTEP_NETWORK_READ_ONLY
        fi
    fi
    if [[ $mode == power ]]; then
        scale=$((75 + pass * 25))
        printf '[Appearance]\nTextScale=%s\n' "$scale" >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
    fi
    if [[ $mode == media-demo ]]; then
        # Isolate the mock from the machine's UDisks service for both passes.
        export DBUS_SYSTEM_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:?}"
        export GIO_USE_VOLUME_MONITOR=unix GIO_USE_VFS=local
        kind=demo
        if [[ $pass == 2 ]]; then kind=encrypted; fi
        python3 -I scripts/media-protocol.py private "$kind" &
        mock=$!
        gdbus wait --session --timeout 5 org.freedesktop.UDisks2
    fi
    : >"$work/log"
    if [[ $mode == updates && $pass == 2 ]]; then
        unset LATERSTEP_UPDATE_PREVIEW
        export LATERSTEP_LOCALE_TEST=1 LATERSTEP_LOCALE_PAGE=appearance
        echo '{"version":"0.3.5","checked":"TEST"}' >"$XDG_STATE_HOME/laterstep/updates/latest"
    fi
    "$exe" >"$work/log" 2>&1 &
    # The process writes the socket name when it is ready.
    server=$!
    for ((i=0;i<100;i++)); do
        if grep -q '^WAYLAND_DISPLAY=' "$work/log"; then break; fi
        if ! kill -0 "$server" 2>/dev/null; then tail -10 "$work/log"; exit 1; fi
        sleep .05
    done
    if [[ $mode == media-demo ]]; then
        echo "模擬 USB $pass/2 ($kind)　実機器への接続と「ディスク」の起動はできません。試験窓を閉じて端末で Enter。"
    elif [[ $mode == media ]]; then
        socket=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$work/log" | head -1)
        [[ -n $socket ]] || exit 1
        # Only the private dbus-run-session started above inherits this socket.
        WAYLAND_DISPLAY="$socket" dbus-update-activation-environment WAYLAND_DISPLAY HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME XDG_CACHE_HOME
        echo "試験 $pass/2　USB の操作は実際の機器に反映されます。コピー中は終了しないでください。試験窓を閉じて端末で Enter。"
    elif [[ $mode == cleanup ]]; then
        for ((i=0;i<200;i++)); do
            if grep -Fxq 'settings-cleanup-ready' "$work/log"; then break; fi
            if ! kill -0 "$server" 2>/dev/null; then break; fi
            sleep .05
        done
        if ! grep -Fxq 'settings-cleanup-ready' "$work/log"; then
            echo "更新履歴と退避先の試験画面を確認できませんでした。" >&2
            tail -10 "$work/log" >&2
            exit 1
        fi
        echo "試験 $pass/2　「その他」の更新履歴と退避先を表示しました。端末の Enter で進みます。"
    elif [[ $mode == network ]]; then
        if [[ $pass == 1 ]]; then
            echo "試験 1/2　Wi-Fi・有線の新画面は表示のみ。詳細設定は実環境です。窓を閉じて端末で Enter。"
        else
            echo "試験 2/2　接続操作を確定すると実際の回線が変わります。窓を閉じて端末で Enter。"
        fi
    elif [[ $mode == drawer-auto ]]; then
        echo "試験 $pass/2　右上の5列×3段の中央段に引き出しがあります。端末の Enter で次へ進みます。"
    elif [[ $mode == drawer ]]; then
        echo "試験 $pass/2　ミキサー直下に引き出しを用意しました。端末の Enter で次へ進みます。"
    elif [[ $mode == v026 ]]; then
        if [[ $pass == 1 ]]; then
            sleep 2
            add_demo
        fi
        echo "試験 $pass/2　新着・履歴、背景、テーマ、メモリ、消灯抑制、ゴミ箱を確認します。端末の Enter で次へ進みます。"
    elif [[ $mode == updates ]]; then
        echo "試験 $pass/2　更新通知と確認画面の見本です。実際の導入は行いません。端末の Enter で進みます。"
    elif [[ $mode == power ]]; then
        echo "試験 $pass/2　文字 $scale%　ミキサー → 電源 → 各項目 → キャンセル。端末の Enter で次へ進みます。"
    elif [[ $mode == picker ]]; then
        echo "試験 $pass/2　ミキサーからカラーピッカーを追加し、背景の #336699 を確認します。端末の Enter で次へ進みます。"
    elif [[ $2 == external ]]; then
        echo "試験 $pass/2　上からスポイトとカウンターです。端末の Enter で次へ進みます。"
    elif [[ $2 == dockapps ]]; then
        echo "試験 $pass/2　各ピンの中央をクリックして開始します。端末の Enter で次へ進みます。"
    elif [[ $2 == wallpaper && $pass == 1 ]]; then
        echo '「壁紙から配色を作る」で色を選び、保存後に端末で Enter を押してください。'
    elif [[ $2 == palette && $pass == 1 ]]; then
        echo '外観でカスタム配色を選んで保存し、端末で Enter を押して試験窓を再起動します。'
    elif [[ $2 == palette || $2 == wallpaper ]]; then
        echo '保存した配色を確認し、端末で Enter を押して試験を終了します。'
    elif [[ $pass == 1 ]]; then
        echo '背景を右クリックしてクラシックを確認し、外観でモダンに変更して保存してください。端末で Enter を押すと再起動します。'
    else
        echo 'モダン表示を確認し、端末で Enter を押すと試験を終了します。'
    fi
    read -r ignored
    stop_preview
done
