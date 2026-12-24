#!/bin/bash
# Isolated input clients, with no connection to the user's IBus or X server.
set -euo pipefail
cd "$(dirname "$0")/.."
client=${1:-gtk4}
backend=${2:-wayland}
case "$client" in
    xim)
        [[ $backend == x11 ]]
        cc -Wall -Wextra tests/ime-xim.c -lX11 -o target/ime-xim
        ;;
    qt5|qt6)
        version=${client#qt}
        if pkg-config --exists "Qt${version}Widgets"; then
            flags=($(pkg-config --cflags --libs "Qt${version}Widgets"))
        else
            root=target/probes
            if [[ $version == 5 ]]; then root=target/ime-qt5-headers; fi
            q=$root/usr/include/$(dpkg-architecture -qDEB_HOST_MULTIARCH)/qt$version
            flags=(-I"$q" -I"$q/QtWidgets" -I"$q/QtCore" -I"$q/QtGui"
                -l:libQt${version}Widgets.so.$version -l:libQt${version}Gui.so.$version -l:libQt${version}Core.so.$version)
        fi
        g++ -std=c++17 -fPIC tests/ime.cpp "${flags[@]}" -o target/ime-$client
        ;;
    gtk3|gtk4|code|google-chrome|brave-browser|flatpak|firefox) ;;
    *) exit 2 ;;
esac
case "$backend" in
    x11|wayland|auto) ;;
    *) exit 2 ;;
esac
host=$WAYLAND_DISPLAY
[[ $host == /* ]] || host="$XDG_RUNTIME_DIR/$host"
runtime=${XDG_RUNTIME_DIR:-}
work=$(mktemp -d)
cleanup() {
    # Browser helpers can still be releasing the disposable profile.
    for _ in {1..10}; do
        sleep .2
        if rm -rf -- "$work" ${profile:+"$profile"} 2>/dev/null; then return; fi
    done
    echo "Temporary profile cleanup failed" >&2
    return 1
}
profile=
trap cleanup EXIT
unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET LATERSTEP_SESSION IBUS_ADDRESS IBUS_ADDRESS_FILE
if [[ $client == firefox ]]; then
    # Snap looks for the compositor socket in the login runtime directory.
    profile=$(mktemp -d "$HOME/snap/firefox/common/laterstep-test.XXXXXXXX")
    export LATERSTEP_FF_PROFILE=$profile
    # snap run registers its transient scope with the login systemd user manager.
    export LATERSTEP_FF_BUS=${DBUS_SESSION_BUS_ADDRESS:?}
    cp tests/ime-browser.html "$profile/input.html"
    printf 'user_pref("browser.shell.checkDefaultBrowser", false);\nuser_pref("browser.aboutwelcome.enabled", false);\n' >"$profile/user.js"
fi
export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache
export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state GSETTINGS_BACKEND=memory GIO_USE_VFS=local
if [[ $client == firefox || $client == flatpak ]]; then
    export XDG_RUNTIME_DIR=${runtime:?}
fi
mkdir -p "$XDG_CONFIG_HOME/"{laterstep,mozc} "$work/code/User"
printf '[Input]\nMethod=mozc\n' >"$XDG_CONFIG_HOME/laterstep/appearance.ini"
printf '{"workbench.startupEditor":"none","telemetry.telemetryLevel":"off","update.mode":"none","extensions.autoCheckUpdates":false,"editor.accessibilitySupport":"off"}\n' >"$work/code/User/settings.json"
touch "$work/input.txt"
flag=
if [[ $backend != auto ]]; then flag=--ozone-platform=$backend; fi
if [[ $client == google-chrome || $client == brave-browser ]]; then
    mkdir -p "$XDG_DATA_HOME/applications"
    cp tests/ime-browser.html "$work/input.html"
    cat >"$XDG_DATA_HOME/applications/$client.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LaterStep Browser IME test
Exec=/usr/bin/$client-stable $flag --no-first-run --no-default-browser-check --disable-background-networking --disable-gpu --user-data-dir=$work/profile --app=file://$work/input.html %U
EOF
fi
if [[ $client == flatpak || $client == firefox ]]; then
    mkdir -p "$XDG_DATA_HOME/applications"
    marker=X-Flatpak
    if [[ $client == firefox ]]; then marker=X-SnapInstanceName; fi
    cat >"$XDG_DATA_HOME/applications/laterstep-input-test.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LaterStep sandbox IME test
$marker=test
Exec=/bin/bash "$PWD/tests/ime-package.sh"
EOF
fi
if [[ $client == code ]]; then
    mkdir -p "$XDG_DATA_HOME/applications"
    cat >"$XDG_DATA_HOME/applications/com.microsoft.VSCode.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=LaterStep Electron IME test
Exec=/usr/share/code/code $flag --disable-extensions --password-store=basic --skip-welcome --skip-release-notes --disable-gpu --user-data-dir "$work/code" "$work/input.txt" %F
EOF
fi
if [[ ${IME_PRIVATE:-0} == 1 ]]; then
    printf '[Appearance]\nPrivateProfile=true\n' >>"$XDG_CONFIG_HOME/laterstep/appearance.ini"
fi
export LATERSTEP_SMOKE=1 LATERSTEP_IME_TEST=1 LATERSTEP_IME_CLIENT=$client LATERSTEP_IME_BACKEND=$backend
dbus-run-session -- timeout -k 3 25 env WAYLAND_DISPLAY="$host" XDG_CURRENT_DESKTOP=LaterStep target/laterstep-smoke
