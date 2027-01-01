#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/phase62
if [[ -n ${RDP_HEADERS:-} ]]; then
    flags=(-isystem "$RDP_HEADERS/freerdp3" -isystem "$RDP_HEADERS/winpr3" -isystem "$RDP_HEADERS/libei-1.0"
           -l:libfreerdp3.so.3 -l:libfreerdp-server3.so.3 -l:libwinpr3.so.3 -l:libei.so.1)
else
    pkg-config --exists freerdp3 freerdp-server3 winpr3 libei-1.0
    read -ra flags <<<"$(pkg-config --libs --cflags freerdp3 freerdp-server3 winpr3 libei-1.0)"
fi
if [[ ${1:-} == --test ]]; then
    cc -Wall -Wextra -Werror tests/remote/bitmap.c -o target/phase62/check-bitmap "${flags[@]}"
    exec target/phase62/check-bitmap
fi
cc -fPIC -Wall -Wextra -Werror -shared -Wl,-z,defs preview/rdp.c -o target/phase62/rdp.so "${flags[@]}"
