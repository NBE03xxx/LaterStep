#!/bin/bash
# Baseline checks without a graphical session, hardware access or power operations.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --check
cargo build --locked
cargo test --locked
python3 -B -m unittest discover -s tests -p 'test_*.py'
python3 -B tests/backup.py
git diff --check
