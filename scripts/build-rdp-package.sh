#!/bin/bash
# Build the optional helper alongside a matching desktop. Never start a listener.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 022
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(date +%s)}
case ${1:-} in
    "") bash scripts/build-session.sh --remote-dev; out=target/remote-dev ;;
    --candidate) bash scripts/build-session.sh --candidate; out=target ;;
    --rebuild-helper) out=target ;;
    *) exit 2 ;;
esac
[[ $(dpkg-deb -f "$out/laterstep-session.deb" Provides) == laterstep-rdp-abi-1 ]]
bash scripts/build-rdp-preview.sh
version=$(dpkg-deb -f "$out/laterstep-session.deb" Version)
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
root=$work/debian/laterstep-rdp
dir=$root/usr/libexec/laterstep/rdp
doc=$root/usr/share/doc/laterstep-rdp
mkdir -p "$root/DEBIAN" "$dir" "$doc"
install -m644 target/phase62/rdp.so "$dir/"
# Remove the stand-alone preview, test credentials relay and fault injection.
sed '/^# begin preview only$/,/^# end preview only$/d' preview/server.py >"$dir/server.py"
python3 -I - "$dir/server.py" <<'PY'
import pathlib, sys
src = pathlib.Path(sys.argv[1]).read_text()
compile(src, "server.py", "exec")
if any(x in src for x in ("LATERSTEP_", "from session import", "print(\"CONNECT", "def permission(")):
    sys.exit("Unexpected preview code")
PY
install -m644 LICENSE "$doc/copyright"
install -m644 /usr/share/doc/libfreerdp3-3/NOTICE "$doc/FreeRDP-NOTICE"
install -m644 /usr/share/common-licenses/Apache-2.0 "$doc/"
printf 'Source: laterstep\n\nPackage: laterstep-rdp\nArchitecture: any\n' >"$work/debian/control"
deps=$(cd "$work" && unset LD_LIBRARY_PATH && dpkg-shlibdeps -O -edebian/laterstep-rdp/usr/libexec/laterstep/rdp/rdp.so)
[[ $deps == shlibs:Depends=lib* ]]
cat >"$root/DEBIAN/control" <<META
Package: laterstep-rdp
Version: $version
Architecture: amd64
X-LaterStep-Platform: ubuntu-26.04
Section: x11
Priority: optional
Maintainer: LaterStep contributors <laterstep@localhost>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: laterstep-rdp-abi-1, ${deps#shlibs:Depends=}, python3, python3-cairo, openssl, gstreamer1.0-tools, gstreamer1.0-plugins-base
Description: Optional single-session RDP helper for LaterStep
 Local approval is required for each connection. No service is installed.
META
(cd "$root" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 md5sum >DEBIAN/md5sums)
dpkg-deb --root-owner-group --build "$root" "$out/laterstep-rdp.deb"
(cd "$out" && sha256sum laterstep-rdp.deb >laterstep-rdp.deb.sha256)
