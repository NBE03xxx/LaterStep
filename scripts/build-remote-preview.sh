#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/phase61
if [[ -n ${LIBEI_INCLUDE_DIR:-} ]]; then
    flags=("-I$LIBEI_INCLUDE_DIR" -l:libei.so.1)
else
    pkg-config --exists libei-1.0
    read -ra flags <<<"$(pkg-config --cflags --libs libei-1.0)"
fi
cc -Wall -Wextra -Werror -shared -fPIC tests/remote/sender.c -o target/phase61/sender.so "${flags[@]}"
cargo build --locked --features remote-preview,smoke-test
cp target/debug/laterstep target/phase61/auto
cargo build --locked --features remote-preview
cp target/debug/laterstep target/phase61/manual
cargo build --locked
