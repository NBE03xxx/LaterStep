#!/bin/bash
# Development tree only. Never replace the running compositor.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$PWD/target/phase642
mkdir -p "$dir/rdp"
if [[ -d target/phase60/root/usr/include/freerdp3 ]]; then
    export RDP_HEADERS=$PWD/target/phase60/root/usr/include
fi
bash scripts/build-rdp-preview.sh
# A running test may still have the previous library mapped.
cp --remove-destination preview/server.py target/phase62/rdp.so "$dir/rdp/"
lib=$PWD/target/kms-deps/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)
if [[ -f $lib/pkgconfig/libseat.pc ]]; then
    export LIBRARY_PATH="$lib" LD_LIBRARY_PATH="$lib" PKG_CONFIG_PATH="$lib/pkgconfig"
fi
cargo build --locked --features kms,remote-session
cp --remove-destination target/debug/laterstep "$dir/laterstep"
