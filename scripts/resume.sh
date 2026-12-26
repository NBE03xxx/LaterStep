#!/bin/bash
# No real login, user applications, or system-wide startup entries.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if [[ $WAYLAND_DISPLAY != /* ]]; then export WAYLAND_DISPLAY="$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; fi
unset LATERSTEP_SESSION DISPLAY XAUTHORITY
export HOME=$work XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache
export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state GIO_USE_VFS=local GSETTINGS_BACKEND=memory
export LATERSTEP_SMOKE=1 XDG_CURRENT_DESKTOP=LaterStep
cfg=$work/config/laterstep
mkdir -p "$cfg" "$work/config/autostart" "$work/data/applications"
id=org.laterstep.WindowStateProbe
printf 'user\ntrue\nexcluded.desktop\n' >"$cfg/session.conf"
printf '%s\tNested-1\t153\t105\t540\t360\n' "$id" >"$cfg/windows.conf"
printf '1\n%s\t2\ttrue\tfalse\n' "$id" >"$work/expected"
cp "$work/expected" "$cfg/resume.conf"
cat >"$work/launch" <<EOF2
#!/bin/bash
echo run >>"$work/runs"
exec /usr/bin/python3 "$PWD/tests/window_state.py"
EOF2
chmod +x "$work/launch"
printf '[Desktop Entry]\nName=Probe\nType=Application\nExec=%s/launch\n' "$work" >"$work/data/applications/$id.desktop"
printf '[Desktop Entry]\nName=Excluded\nType=Application\nExec=/usr/bin/touch %s/failed\n' "$work" >"$work/config/autostart/excluded.desktop"
run_session() {
    LATERSTEP_RESUME_TEST=$1 timeout -k 2 10 dbus-run-session -- target/laterstep-smoke
    [[ ! -e "$work/failed" && ! -e "$cfg/session.active" ]]
}
printf '[Desktop Entry]\nName=Manual\nType=Application\nExec=/usr/bin/touch %s/manual-started\n' "$work" >"$work/data/applications/manual.desktop"
cp "$work/config/autostart/excluded.desktop" "$work/data/applications/disabled.desktop"
printf '+ manual\n- disabled\n+ not-installed\n' >"$cfg/login-apps.conf"
run_session restore
[[ -e "$work/manual-started" ]]
mv "$work/manual-started" "$work/manual-checked"
diff "$work/expected" "$cfg/resume.conf"
printf '+ %s\n- manual\n' "$id" >"$cfg/login-apps.conf"
cp "$work/data/applications/$id.desktop" "$work/config/autostart/"
run_session restore
[[ $(wc -l <"$work/runs") == 2 && ! -e "$work/manual-started" ]]
echo "PASS manual autostart, disabled, missing, XDG and resume deduplication"
printf '1\n%s\t2\tfalse\ttrue\n' "$id" >"$work/expected"
cp "$work/expected" "$cfg/resume.conf"
run_session minimized
diff "$work/expected" "$cfg/resume.conf"
cat /proc/sys/kernel/random/boot_id >"$cfg/session.active"
printf '1' >"$cfg/restore.in-progress"
printf 'untouched' >"$cfg/before-restore.json"
run_session recover
[[ ! -e "$cfg/restore.in-progress" ]]
grep -Fxq untouched "$cfg/before-restore.json"
printf '[invalid\n' >"$cfg/appearance.ini"
run_session recover
grep -Fxq '[invalid' "$cfg"/recovery-*/appearance.ini
[[ $(wc -l <"$work/runs") == 3 ]]
echo "PASS duplicate and exclusion checks, interrupted session and damaged settings"

printf '+ manual\n' >"$cfg/login-apps.conf"
printf 'off\nfalse\n' >"$cfg/session.conf"
printf 'example\n' >"$cfg/muted-banners"
/usr/bin/python3 -I - "$cfg" <<'PYTHON'
import runpy
import sys
from pathlib import Path
root = Path(sys.argv[1])
backup = runpy.run_path("src/backup.py")
backup["atomic_text"](root / "restore.pending", backup["snapshot"](root))
PYTHON
printf 'user\nfalse\n' >"$cfg/session.conf"
printf 'changed\n' >"$cfg/muted-banners"
run_session backup
[[ ! -e "$work/manual-started" && -f "$cfg/before-restore.json" && ! -e "$cfg/restore.pending" && ! -e "$cfg/resume.conf" ]]
grep -Fxq example "$cfg/muted-banners"
grep -Fxq off "$cfg/session.conf"
[[ $(wc -l <"$work/runs") == 3 ]]
echo "PASS login applies pending backup before launching apps"
