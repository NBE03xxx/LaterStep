#!/bin/bash
# Simulate separate GDM logins on a nested display using disposable pins.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
unset LATERSTEP_SESSION DISPLAY XAUTHORITY
export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache
export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state GIO_USE_VFS=local GSETTINGS_BACKEND=memory
export LATERSTEP_SMOKE=1 XDG_CURRENT_DESKTOP=LaterStep
if [[ -d target/dockapp-deps/usr ]]; then
    export PATH="$PWD/target/dockapp-deps/usr/bin:$PATH"
    export PYTHONPATH="$PWD/target/dockapp-deps/usr/lib/python3/dist-packages"
fi
cfg=$work/config/laterstep
mkdir -p "$cfg"
printf 'user\nfalse\n' >"$cfg/session.conf"
for scope in Dock Clip1 Clip9; do
    printf '[%s clock]\nOptions=wmclock\\n0\\n\\ntrue\\ntrue\n' "$scope"
done >"$cfg/pin-options.ini"
printf '[Clip2 clock]\nOptions=wmclock\\n0\\n\\ntrue\n' >>"$cfg/pin-options.ini"
run_login() {
    LATERSTEP_RESUME_TEST=$1 timeout -k 2 16 dbus-run-session -- bash -c '
        path=$XDG_CONFIG_HOME/laterstep-test-$$
        mkdir -p "$path"
        printf "4 clock\n0 clock\n1 clock\nclip8 clock\n" >"$path/pins"
        exec target/laterstep-smoke'
    test ! -e "$cfg/session.active"
}
run_login dockapps
run_login dockapps
cat /proc/sys/kernel/random/boot_id >"$cfg/session.active"
run_login dockapps-recovery
printf 'off\nfalse\n' >"$cfg/session.conf"
run_login dockapps-off
