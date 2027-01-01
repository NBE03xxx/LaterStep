#!/bin/bash
# Only modify a temporary dpkg database. No services or host package changes.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
out=$PWD/target/remote-dev
base=$out/laterstep-session.deb
addon=$out/laterstep-rdp.deb
work=$(mktemp -d "$out/test.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
root=$work/root
db=$root/var/lib/dpkg
lib=$root/usr/libexec/laterstep
mkdir -p "$db/info"
(cd "$out" && sha256sum -c laterstep-{session,rdp}.deb.sha256)
version=$(dpkg-deb -f "$base" Version)
release=$(python3 -I -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
[[ $version == "$(dpkg-deb -f "$addon" Version)" ]]
if [[ ${1:-} == --candidate ]]; then
    shift
    [[ $release =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && $version == "$release" ]]
else
    prefix="${release%%~*}~dev"
    [[ $version == "$prefix"* && ${version#"$prefix"} =~ ^[0-9]+$ ]]
fi
[[ $(dpkg-deb -f "$base" Provides) == laterstep-rdp-abi-1 ]]
for file in "$base" "$addon"; do
    dpkg-deb --ctrl-tarfile "$file" | tar tf - >"$work/list"
    if grep -Ev '^\./(control|md5sums)?$' "$work/list"; then exit 1; fi
done
dpkg-deb --fsys-tarfile "$addon" | tar tf - >"$work/list"
if grep -Ev '/$|^\./usr/(libexec/laterstep/rdp/(server.py|rdp.so)|share/doc/laterstep-rdp/(copyright|FreeRDP-NOTICE|Apache-2.0))$' "$work/list"; then exit 1; fi
touch "$work/empty"
for option in --no-install-recommends --install-recommends; do
    apt-get -s "$option" -o Dir::State::status="$work/empty" -o Dir::Cache::pkgcache="" \
        -o Dir::Cache::srcpkgcache="" -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources \
        -o Dir::Etc::sourceparts=- install "$base" "$addon" >"$work/plan"
    grep '^Conf laterstep-' "$work/plan"
    if grep -qE '^Inst (openssh-server|xrdp) ' "$work/plan"; then exit 1; fi
done
# Seed dependency metadata only. Never copy the host's maintainer scripts.
python3 -I - "$db" <<'PY'
from pathlib import Path
import sys
db = Path(sys.argv[1])
with (db/'status').open('w') as f:
    for item in Path('/var/lib/dpkg/status').read_text().split('\n\n'):
        if item.startswith('Package: ') and not item.startswith('Package: laterstep-'):
            f.write(item+'\n\n')
            name=item.splitlines()[0].split()[1]
            if '\nMulti-Arch: same\n' in item:
                name+=':'+item.split('\nArchitecture: ')[1].splitlines()[0]
            (db/'info'/(name+'.list')).touch()
PY
mkdir -p "$root/usr/share/wayland-sessions" "$root/home/test/.config/laterstep"
for session in ubuntu gnome; do
    file="/usr/share/wayland-sessions/$session.desktop"
    if [[ -f $file ]]; then cp "$file" "$root$file"; else echo "$session" >"$root$file"; fi
done
echo 'preserve' >"$root/home/test/.config/laterstep/appearance.ini"
sha256sum "$root"/usr/share/wayland-sessions/*.desktop "$root/home/test/.config/laterstep/appearance.ini" >"$work/keep"
run_dpkg() {
    PATH="$PATH:/usr/sbin:/sbin" fakeroot dpkg --root="$root" --log="$work/dpkg.log" --no-triggers "$@" >"$work/output" 2>&1 || { tail "$work/output"; return 1; }
    sha256sum --quiet -c "$work/keep"
    [[ ! -e $root/etc/xdg/autostart ]]
}
if [[ -n ${1:-} ]]; then
    [[ $(dpkg-deb -f "$1" Package) == laterstep-session && $(dpkg-deb -f "$1" Version) == 0.3.3 ]]
    echo "553f9d356bdc5e1541ff326cf2a5539df7532fd0d74883e7127a0f2ecb204420  $1" | sha256sum -c -
    run_dpkg --install "$1"
fi
if run_dpkg --install "$addon" >"$work/reject"; then exit 1; fi
grep -q laterstep-rdp-abi-1 "$work/reject"
run_dpkg --purge laterstep-rdp
if [[ -n ${2:-} ]]; then
    for pkg in laterstep-session laterstep-rdp; do
        file="$2/$pkg.deb"
        [[ $(dpkg-deb -f "$file" Package) == "$pkg" ]]
        dpkg --compare-versions "$(dpkg-deb -f "$file" Version)" lt "$version"
        dpkg-deb --ctrl-tarfile "$file" | tar tf - >"$work/list"
        if grep -Ev '^\./(control|md5sums)?$' "$work/list"; then exit 1; fi
    done
    run_dpkg --install "$2/laterstep-session.deb" "$2/laterstep-rdp.deb"
    run_dpkg --install "$base"
    run_dpkg --install "$addon"
    run_dpkg --remove laterstep-rdp
fi
run_dpkg --install "$base"
[[ ! -e $lib/rdp ]]
for lang in ja en; do
    grep -Fq "data-route=\"$lang/settings-remote\"" "$root/usr/share/doc/laterstep-session/help.html"
done
run_dpkg --install "$addon"
(cd "$root" && md5sum --quiet -c "$db/info/laterstep-rdp.md5sums")
ldd -r "$lib/rdp/rdp.so" >"$work/links"
if grep -E 'not found|undefined symbol' "$work/links"; then exit 1; fi
for element in fdsrc rawvideoparse videoconvert videoscale fdsink; do gst-inspect-1.0 "$element" >/dev/null; done
if python3 -I "$lib/rdp/server.py" 2>"$work/error"; then exit 1; fi
grep -Fxq 'Session channel required' "$work/error"
if run_dpkg --remove laterstep-session >"$work/removal"; then exit 1; fi
grep -q laterstep-rdp "$work/removal"
run_dpkg --remove laterstep-rdp
[[ ! -e $lib/rdp && -x $lib/laterstep ]]
(cd "$root" && md5sum --quiet -c "$db/info/laterstep-session.md5sums")
run_dpkg --install "$addon"
run_dpkg --purge laterstep-rdp laterstep-session
[[ ! -e $lib ]]
echo 'PASS isolated dependency, installation, removal, reinstallation and purge'
