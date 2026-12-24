#!/bin/bash
set -eu
prefix=laterstep
if [[ $LATERSTEP_IME_CLIENT == firefox ]]; then prefix=wayland; fi
[[ $WAYLAND_DISPLAY =~ ^$prefix-[0-9]+$ && -z ${IBUS_ADDRESS-} && -z ${GTK_IM_MODULE-} ]]
case "$LATERSTEP_IME_CLIENT" in
    flatpak)
        exec flatpak run --socket=wayland --command=python3 org.gnome.Platform//50 \
            -c "$(cat "$(dirname "$0")/ime-gtk.py")" > "$HOME/input.txt"
        ;;
    firefox)
        export DBUS_SESSION_BUS_ADDRESS=${LATERSTEP_FF_BUS:?}
        profile=${LATERSTEP_FF_PROFILE:?}
        exec /snap/bin/firefox --no-remote --new-instance --profile "$profile" "file://$profile/input.html"
        ;;
    *) exit 2 ;;
esac
