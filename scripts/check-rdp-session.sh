#!/bin/bash
# The manual desktop trial uses two visible windows and no synthetic input.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
ulimit -c 0
unset LS_QUALITY_CHECK LS_QUALITY_PRESET LS_VIDEO_SIZE LS_SOURCE_SIZE LS_SOURCE_SCALE
unset LS_SETTINGS_CHECK LS_DESKTOP_CHECK LS_CLIENT_DISPLAY LS_CLIENT_AUTH LS_LOCAL_HOST
case ${1:-manual} in
    quality) export LS_DESKTOP_CHECK=1 LS_SETTINGS_CHECK=1 ;;
    quality-auto)
        export LS_QUALITY_CHECK=1 LS_SOURCE_SIZE=2560x1600 LS_SOURCE_SCALE=1
        case ${2:-standard} in
            light) export LS_QUALITY_PRESET=light LS_VIDEO_SIZE=1024x640 ;;
            standard) export LS_QUALITY_PRESET=standard LS_VIDEO_SIZE=1280x800 ;;
            high) export LS_QUALITY_PRESET=high LS_VIDEO_SIZE=1920x1200 ;;
            native) export LS_QUALITY_PRESET=native LS_VIDEO_SIZE=2560x1600 ;;
            wide) export LS_QUALITY_PRESET=standard LS_SOURCE_SIZE=1920x1080 LS_VIDEO_SIZE=1280x720 LS_SOURCE_SCALE=1.5 ;;
            wide-light|wide-standard|wide-high|wide-native)
                export LS_SOURCE_SIZE=2560x1440 LS_SOURCE_SCALE=2 LS_QUALITY_PRESET=${2#wide-}
                case $LS_QUALITY_PRESET in
                    light) export LS_VIDEO_SIZE=1024x576 ;;
                    standard) export LS_VIDEO_SIZE=1280x720 ;;
                    high) export LS_VIDEO_SIZE=1920x1080 ;;
                    native) export LS_VIDEO_SIZE=2560x1440 ;;
                esac ;;
            classic) export LS_QUALITY_PRESET=standard LS_SOURCE_SIZE=1600x1200 LS_VIDEO_SIZE=1280x960 ;;
            *) exit 2 ;;
        esac ;;
    desktop|desktop-auto) export LS_DESKTOP_CHECK=1 ;;
    settings|settings-auto) export LS_SETTINGS_CHECK=1 ;;
esac
case ${1:-manual} in
    manual|settings|guide|desktop|quality)
        host=${WAYLAND_DISPLAY:-wayland-0}
        [[ $host == /* ]] || host=$XDG_RUNTIME_DIR/$host
        [[ -S $host ]] || exit 1
        export LS_LOCAL_HOST=$host
        if [[ ${1:-} == desktop || ${1:-} == quality ]]; then
            export LS_CLIENT_DISPLAY=${DISPLAY:?XWayland is required}
            export LS_CLIENT_AUTH=${XAUTHORITY:-$HOME/.Xauthority}
        fi ;;

    auto|settings-auto|desktop-auto|quality-auto) unset LS_LOCAL_HOST ;;
    *) exit 2 ;;
esac
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS LATERSTEP_SESSION LATERSTEP_SMOKE LATERSTEP_PORTAL_TEST LATERSTEP_REMOTE_PREVIEW LATERSTEP_RDP_PREVIEW
if [[ -x target/phase60/root/usr/bin/xfreerdp ]]; then
    export PATH=$PWD/target/phase60/root/usr/bin:$PATH
    export LD_LIBRARY_PATH=$PWD/target/phase60/root/usr/lib/x86_64-linux-gnu
fi
work=$(mktemp -d /dev/shm/laterstep-session.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
export LS_SESSION_CHECK=1 HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config
export XDG_CACHE_HOME=$work/cache XDG_STATE_HOME=$work/state XDG_DATA_HOME=$work/data
export GSETTINGS_BACKEND=memory GIO_USE_VFS=local XDG_CURRENT_DESKTOP=LaterStep
unset GNOME_KEYRING_CONTROL IBUS_ADDRESS IBUS_ADDRESS_FILE LATERSTEP_SCALES
if [[ ${1:-} == guide ]]; then
    # Use the actual session helper, never the regression credentials relay.
    export WAYLAND_DISPLAY=$LS_LOCAL_HOST LATERSTEP_OUTPUTS=1 LATERSTEP_SCALE=1
    export LATERSTEP_RDP_SESSION=1 LATERSTEP_LOCALE_TEST=1 LATERSTEP_LOCALE_PAGE=remote
    export GTK_A11Y=none
    echo '試験用ホームは終了時に消えます。保存する場合は別の場所を選んでください。'
    echo 'Temporary home is removed on exit. Save elsewhere to keep the file.'
    timeout -k 5 900 dbus-run-session -- "${LS_SESSION_BUILD:-target/phase642}/laterstep"
    exit
fi
run=(xvfb-run -a -s "-noreset -screen 0 ${LS_SOURCE_SIZE:-1280x800}x24 -nolisten tcp")
if [[ -z ${LS_LOCAL_HOST:-} ]]; then
    run+=(bash -c 'export LS_TEST_DISPLAY=$DISPLAY LS_TEST_AUTH=$XAUTHORITY; exec xvfb-run -a -s "-noreset -screen 0 ${LS_VIDEO_SIZE:-1280x800}x24 -nolisten tcp" "$@"' test)
fi
limit=300
# Allow the full 70 s startup window plus 240 s of use and orderly shutdown.
if [[ ${1:-} == desktop || ${1:-} == quality ]]; then limit=330; fi
timeout -k 5 "$limit" "${run[@]}" dbus-run-session -- /usr/bin/python3 tests/remote/login.py </dev/null
