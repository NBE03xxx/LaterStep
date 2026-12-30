#!/bin/bash
# Validate a local build only. Never install into the running OS.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
deb=$PWD/target/laterstep-session.deb
old=${1:-}
pkg=laterstep-session
work=$(mktemp -d "$PWD/target/pkg-test.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
root=$work/root
db=$root/var/lib/dpkg
mkdir -p "$db/info"
(cd target && sha256sum -c laterstep-session.deb.sha256)
version=$(dpkg-deb -f "$deb" Version)
if [[ $version == *~local* ]]; then
    dpkg --compare-versions "$version" lt "${version%~local*}"
else
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
    dpkg --compare-versions "$(SOURCE_DATE_EPOCH=0 python3 -I scripts/session-version.py)" lt "$version"
fi
if [[ -n $old ]]; then
    dpkg --compare-versions "$(dpkg-deb -f "$old" Version)" lt "$version"
fi
for artifact in "$deb" ${old:+"$old"}; do
    [[ $(dpkg-deb -f "$artifact" Package) == "$pkg" ]]
    [[ $(dpkg-deb -f "$artifact" Architecture) == "$(dpkg --print-architecture)" ]]
    python3 - "$artifact" <<'PY'
import io
from pathlib import PurePosixPath
import subprocess
import sys
import tarfile

for option in ("--ctrl-tarfile", "--fsys-tarfile"):
    archive = subprocess.check_output(["dpkg-deb", option, sys.argv[1]])
    for item in tarfile.open(fileobj=io.BytesIO(archive)):
        path = PurePosixPath(item.name)
        if (item.uid or item.gid or item.mode & 0o7022 or path.is_absolute()
                or ".." in path.parts or not (item.isfile() or item.isdir())):
            sys.exit(f"unsafe archive member: {path}")
        if item.isdir():
            continue
        if option == "--ctrl-tarfile":
            allowed = str(path) in ("control", "md5sums")
        else:
            allowed = str(path) in (
                "usr/libexec/laterstep/polkit-mate-authentication-agent-1",
                "usr/bin/laterstep-help", "usr/share/applications/org.laterstep.Help.desktop",
                "usr/bin/laterstep-check", "usr/libexec/laterstep/laterstep",
                "usr/bin/laterstep-update", "usr/libexec/laterstep/backup.py",
                "usr/libexec/laterstep/updates.py",
                "usr/libexec/laterstep/session", "usr/lib/systemd/user/laterstep-session.target",
                "usr/share/wayland-sessions/laterstep.desktop",
                "usr/share/xdg-desktop-portal/portals/laterstep.portal",
                "usr/share/xdg-desktop-portal/laterstep-portals.conf"
            ) or path.parent == PurePosixPath("usr/share/doc/laterstep-session")
        if not allowed:
            sys.exit(f"unexpected package file: {path}")
PY
done

# Test the native distribution with an empty inventory and no APT cache writes.
. /etc/os-release
apt_options=(-o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources -o Dir::Etc::sourceparts=-)
session=ubuntu
if [[ $ID == debian ]]; then
    [[ ${VERSION_ID:-} == 13 && $version == *~local*+deb13 ]]
    apt_options=()
    session=gnome
else
    [[ $version != *+deb13 ]]
fi
touch "$work/empty"
for mode in --no-install-recommends --install-recommends; do
    apt-get -s "$mode" -o Dir::State::status="$work/empty" \
        "${apt_options[@]}" -o Dir::Cache::pkgcache="" -o Dir::Cache::srcpkgcache="" \
        install "$deb" >"$work/plan"
    grep -q "^Conf $pkg " "$work/plan"
    grep 'newly installed' "$work/plan"
done

# Copy only the status records for direct dependencies. Do not import maintainer scripts.
python3 - "$db" "$deb" ${old:+"$old"} <<'PY'
from pathlib import Path
import subprocess
import sys

db = Path(sys.argv[1])
names = set()
for package in sys.argv[2:]:
    deps = subprocess.check_output(["dpkg-deb", "-f", package, "Depends"], text=True)
    names.update(dep.split()[0] for dep in deps.split(","))
with (db / "status").open("w") as status:
    for record in Path("/var/lib/dpkg/status").read_text().split("\n\n"):
        if not record:
            continue
        name = record.splitlines()[0].removeprefix("Package: ")
        if name in names:
            status.write(record + "\n\n")
            (db / "info" / (name + ".list")).touch()
PY
for file in usr/bin/swaylock usr/bin/Xwayland etc/pam.d/swaylock; do
    install -Dm755 "/$file" "$root/$file"
done
userfile=$root/home/test/.config/laterstep/appearance.ini
other=$root/usr/share/wayland-sessions/$session.desktop
mkdir -p "$(dirname "$userfile")" "$(dirname "$other")"
echo 'existing preferences' >"$userfile"
echo 'existing session' >"$other"
sha256sum "$userfile" "$other" >"$work/keep"
run_dpkg() {
    PATH="$PATH:/usr/sbin:/sbin" fakeroot dpkg --root="$root" --log="$work/dpkg.log" --no-triggers "$@" >"$work/output" 2>&1 ||
        { tail -20 "$work/output"; return 1; }
    sha256sum --quiet -c "$work/keep"
}
check=$root/usr/bin/laterstep-check
binary=$root/usr/libexec/laterstep/laterstep
if [[ -n $old ]]; then
    run_dpkg --install "$old"
    test -x "$binary"
    echo "PASS previous version"
fi
run_dpkg --install "$deb"
"$root/usr/bin/laterstep-update" --help | grep -q live
cmp scripts/session-update.py "$root/usr/bin/laterstep-update"
cmp src/backup.py "$root/usr/libexec/laterstep/backup.py"
cmp src/updates.py "$root/usr/libexec/laterstep/updates.py"
agent=$root/usr/libexec/laterstep/polkit-mate-authentication-agent-1
test -x "$agent"
test ! -e "$root/etc/xdg/autostart"
test -s "$root/usr/share/doc/$pkg/mate-polkit.copyright"
grep -qx 'Package: mate-polkit' "$root/usr/share/doc/$pkg/mate-polkit.source"
dpkg-deb -f "$deb" Depends | grep -q 'libpolkit-agent-1-0'
if dpkg-deb -f "$deb" Depends Recommends | grep -q 'mate-polkit'; then exit 1; fi
cmp "$binary" target/release/laterstep
if grep -aFq "$HOME/" "$binary"; then echo 'Embedded home path'; exit 1; fi
ldd "$binary" >"$work/libs"
if grep 'not found' "$work/libs"; then exit 1; fi
doc=$root/usr/share/doc/$pkg
help_cmd=$root/usr/bin/laterstep-help
help_entry=$root/usr/share/applications/org.laterstep.Help.desktop
test -x "$help_cmd"
cmp packaging/laterstep.desktop "$root/usr/share/wayland-sessions/laterstep.desktop"
grep -Fxq "X-GDM-SessionRegisters=true" "$root/usr/share/wayland-sessions/laterstep.desktop"
cmp packaging/laterstep-help "$help_cmd"
cmp packaging/org.laterstep.Help.desktop "$help_entry"
python3 scripts/build-help.py "$work/help.html"
cmp "$work/help.html" "$doc/help.html"
{
    cat LICENSE
    printf '\n'
    cat packaging/plasma-notice.txt
    if [[ $ID == debian ]]; then
        printf '\n'
        cat packaging/mate-polkit-notice.txt
    fi
} | cmp - "$doc/copyright"
if [[ $ID == debian ]]; then
    cmp third_party/mate-polkit-LGPL-2.txt "$doc/mate-polkit-LGPL-2.txt"
    [[ $(dpkg-deb -f "$deb" X-LaterStep-Platform) == debian-13 ]]
fi
cmp "$doc/plasma-notice.txt" packaging/plasma-notice.txt
cmp "$doc/LGPL-2.1.txt" third_party/LGPL-2.1.txt
cmp "$doc/Smithay-MIT.txt" third_party/Smithay-MIT.txt
gzip -t "$doc/dependencies.txt.gz"
gzip -dc "$doc/dependencies.txt.gz" >"$work/notices"
python3 packaging/notices.py --require-reviewed >"$work/expected-notices"
cmp "$work/expected-notices" "$work/notices"
for crate in drm-fourcc libseat libseat-sys pixman pixman-sys; do
    grep -Fq " / third_party/cargo/$crate.txt" "$work/notices"
done
for credit in "src/protocols/blur.xml" "LICENSES/LGPL-2.1-or-later.txt" "src/spin/LICENSE" "protocols/COPYING" "plasma-wayland-protocols/LICENSES/MIT-CMU.txt" "option-ext 0.2.0 / src/lib.rs" "option-ext 0.2.0 / src/impl.rs" "fake-input.xml" "api_egl/api/egl.xml"; do
    grep -Fq "$credit" "$work/notices"
done
for language in ja en; do cmp "$doc/quickstart.$language.md" "docs/quickstart.$language.md"; done
cmp "$doc/quickstart.ja.svg" docs/quickstart.ja.svg
cmp "$doc/quickstart.en.svg" docs/quickstart.en.svg
"$check" --root "$root" >"$work/en"
grep -F "[OK] LaterStep $version" "$work/en"
"$check" --root "$root" --report >"$work/report"
report_version=${version%~local*}
report_version=${report_version%~stable}
grep -Fx "laterstep-session: ${report_version/~preview./-}" "$work/report"
if grep -Fq "$root" "$work/report"; then exit 1; fi
LC_ALL=ja_JP.UTF-8 "$check" --root "$root" >"$work/ja"
grep -F "[正常] LaterStep $version" "$work/ja"
if DISPLAY=:99 "$root/usr/libexec/laterstep/session" 2>"$work/err"; then exit 1; fi
grep -F 'Select LaterStep' "$work/err"
echo 'changed' >>"$doc/quickstart.en.md"
if "$check" --root "$root" >"$work/damaged"; then exit 1; fi
grep -q 'quickstart.en.md' "$work/damaged"
run_dpkg --install "$deb"
"$check" --root "$root" >/dev/null
run_dpkg --remove "$pkg"
for path in "$agent" "$help_cmd" "$help_entry" "$doc/help.html" "$root/usr/share/xdg-desktop-portal/portals/laterstep.portal" "$binary" "$check" "$doc" "$root/usr/share/wayland-sessions/laterstep.desktop" \
    "$root/usr/lib/systemd/user/laterstep-session.target" "$root/usr/share/xdg-desktop-portal/laterstep-portals.conf"; do
    [[ ! -e $path ]]
done
run_dpkg --install "$deb"
"$check" --root "$root" >/dev/null
run_dpkg --purge "$pkg"
[[ ! -e $binary ]]
echo 'PASS installation, integrity, repair, removal, reinstallation, purge and preservation'
