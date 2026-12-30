#!/bin/bash
# Read-only checks inside the test guest. No login or power actions.
set -euo pipefail
agent=/usr/libexec/laterstep/polkit-mate-authentication-agent-1
phase=${1:-}
case "$phase" in
    clean|installed|running|removed) ;;
    *) echo "Usage: $0 clean|installed|running|removed" >&2; exit 2 ;;
esac

require() {
    if ! "$@"; then
        printf 'FAIL %s: %s\n' "$phase" "$*" >&2
        exit 1
    fi
}

installed() {
    [[ $(dpkg-query -W -f='${db:Status-Status}' "$1" 2>/dev/null) == installed ]]
}

require test "$(systemd-detect-virt --vm || true)" = kvm
require systemctl is-active --quiet display-manager.service
. /etc/os-release
if [[ $ID == debian && ${VERSION_ID:-} == 13 ]]; then
    require test -f /usr/share/wayland-sessions/gnome.desktop
else
    require test -f /usr/share/wayland-sessions/ubuntu.desktop
fi
case "$phase" in
    clean|removed)
        if installed laterstep-session; then
            echo "FAIL: LaterStep is still installed" >&2
            exit 1
        fi
        for f in "$agent" /usr/bin/laterstep-help /usr/share/doc/laterstep-session/help.html /usr/share/applications/org.laterstep.Help.desktop \
                 /usr/share/wayland-sessions/laterstep.desktop /usr/libexec/laterstep/laterstep \
                 /usr/libexec/laterstep/session /usr/bin/laterstep-check \
                 /usr/share/xdg-desktop-portal/laterstep-portals.conf /usr/lib/systemd/user/laterstep-session.target; do
            require test ! -e "$f"
        done
        if [[ $phase == clean ]]; then
            require test ! -e "${XDG_CONFIG_HOME:-$HOME/.config}/laterstep"
        else
            require pgrep -u "$UID" -x gnome-shell >/dev/null
        fi
        ;;
    installed|running)
        require installed laterstep-session
        require laterstep-check
        require test -x "$agent"
        require test -x /usr/bin/laterstep-help
        require test -s /usr/share/doc/laterstep-session/help.html
        require test -f /usr/share/applications/org.laterstep.Help.desktop
        if [[ $phase == running ]]; then
            require pgrep -u "$UID" -x laterstep >/dev/null
            require systemctl --user is-active --quiet laterstep-session.target
            require test "$(pgrep -u "$UID" -fc "^$agent$" || true)" = 1
            require installed ibus-mozc
            require installed fonts-noto-cjk
        fi
        ;;
esac
echo "PASS $phase"
