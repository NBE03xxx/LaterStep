#!/bin/bash
# Run from a graphical Wayland session with the smoke build. No personal input.
set -euo pipefail
cd "$(dirname "$0")/.."
export XKB_DEFAULT_LAYOUT=jp
run_test() {
    echo "Testing $1 ($2)"
    bash scripts/ime-clients.sh "$1" "$2"
}
for client in gtk3 gtk4 qt5 qt6; do
    run_test "$client" wayland
    run_test "$client" x11
done
run_test xim x11
for client in google-chrome brave-browser code; do
    if ! command -v "$client" >/dev/null; then
        echo "SKIP $client"
        continue
    fi
    for backend in auto wayland x11; do run_test "$client" "$backend"; done
done
if flatpak info org.gnome.Platform//50 >/dev/null 2>&1; then
    run_test flatpak wayland
else
    echo "SKIP Flatpak GNOME 50"
fi
