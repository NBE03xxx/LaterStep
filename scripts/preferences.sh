#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work" XDG_CONFIG_HOME="$work" XDG_CACHE_HOME="$work/cache" XDG_STATE_HOME="$work/state"
export GSETTINGS_BACKEND=memory GSK_RENDERER=cairo vblank_mode=0
mkdir -p "$work/laterstep"
mkdir -p "$work/autostart"
printf '[Desktop Entry]\nType=Application\nName=Example\nExec=/usr/bin/true\n' >"$work/autostart/example.desktop"
printf 'broken' >"$work/autostart/broken.desktop"
export XDG_DATA_HOME="$work/data"
/usr/bin/python3 -I tests/update_fixture.py "$work"
mkdir -p "$XDG_DATA_HOME/applications"
for id in probe-menu probe-dock probe-clip probe-manual; do
    printf '[Desktop Entry]\nType=Application\nName=000 %s\nExec=/usr/bin/true\n' "$id" >"$XDG_DATA_HOME/applications/$id.desktop"
done
# Use a separate theme root so these cases do not depend on the host theme.
themes="$XDG_DATA_HOME/themes"
mkdir -p "$themes"/{Probe3,ProbeBoth}/gtk-3.0 "$themes"/{Probe4,ProbeBoth}/gtk-4.0
for folder in "$themes"/Probe*/gtk-*/; do touch "${folder}gtk.css"; done
/usr/bin/python3 -I - <<'PYTEST'
import gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, GLib
exec(open("src/settings_i18n.py").read())
exec(open("src/design.py").read())
pix = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, True, 8, 64, 64)
pix.fill(0xabcdef00)
assert wallpaper_colors(pix) == []
pix.fill(0x888888ff)
assert wallpaper_colors(pix) == ["888888"]
pix.new_subpixbuf(0, 0, 20, 64).fill(0xff0000ff)
pix.new_subpixbuf(20, 0, 10, 64).fill(0xee1100ff)
pix.new_subpixbuf(30, 0, 10, 64).fill(0x0000ff00)
assert wallpaper_colors(pix) == ["f90600", "888888"]
print("PASS wallpaper transparency, ranking and similar colors")
choices = gtk_themes("ProbeMissing")
for name, status in [("Probe3", "GTK 3"), ("Probe4", "GTK 4"),
                     ("ProbeBoth", "GTK 3・4"), ("ProbeMissing", "未確認")]:
    assert choices[name] == f"［{status}］{name}"
print("PASS GTK theme versions")
PYTEST
file="$work/laterstep/appearance.ini"
printf '[Appearance]\nPrivateProfile=true\n[Status]\nClock=false\nHiddenItems=offline;\n' >"$file"
LATERSTEP_FIXTURE_HOME="$work" LATERSTEP_SMOKE=1 LATERSTEP_PREFS_TEST=1 timeout -k 2 26 target/laterstep-smoke | tee "$work/render.log"
grep -Fxq "background-ready fit" "$work/render.log"
grep -Fxq "background-ready horizontal" "$work/render.log"
for entry in Count=7 Name7=資料 RememberApps=true First=probe-menu Hidden=probe-dock Left=true ButtonStyle=color History=33 MenuTransparency=true Placement=bottom,17,0,left,0,0,right,0,50,0 Panels=maximized MenuStyle=classic RemovableMedia=start GroupMinimized=true DesktopCorner=false Reveal=dwell AlwaysVisible=running Clock=true Bell=false HiddenItems=offline Order=Network,IME,Clock,Volume,Battery,Bluetooth,Bell,Tray PrivateProfile=true \
    DarkPinPalette=navy LightPinPalette=custom PinFill=diagonal \
    IconSize=80 Frameorg.gnome.Nautilus=csd Mode=light DarkPalette=custom LightPalette=custom DarkAccent=ffec44 LightAccent=220044 Gradient=false FontSize=12 CursorSize=32 'Default=horizontal|172430|426880|' 'Workspace2=solid|ac7621|426880|'; do
    grep -Fxq "$entry" "$file"
done
grep -Fxq "LockScreen=fill|345678|345678|$PWD/docs/clip.png" "$file"
echo "PASS independent lock background, theme isolation, reset and revert"
! grep -q '^Workspace1=' "$file"
stick=
if [[ ${LATERSTEP_TEST_STICK:-} == middle ]]; then
    stick=",145,true,120,85,true,false"
fi
grep -Fxq "115,true,false,100,false,400,30,200,jp,40,38,0,0,false,true,true,true$stick" "$work/laterstep/input.conf"
grep -Fxq "10,5,30,5,2,15,20" "$work/laterstep/idle.conf"
echo "PASS power settings and icon size"
echo "PASS input settings and shortcuts"
echo "PASS saved Dock, status, appearance and workspace backgrounds"
diff -u <(printf 'user\ntrue\nexample.desktop\n') "$work/laterstep/session.conf"
echo "PASS session settings, backup and restore cancellation"
diff -u <(printf '+ probe-clip\n+ probe-dock\n+ probe-menu\n') "$work/laterstep/login-apps.conf"
grep -q '^PASS autostart drag' "$work/render.log"
test -s "$work/laterstep/themes/試験.json"
LATERSTEP_SMOKE=1 LATERSTEP_DESKTOP_TEST=1 timeout -k 2 8 target/laterstep-smoke | grep '^PASS desktop restart'
