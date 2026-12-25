#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
echo "==> Building easy-quest (release)..."
cargo build --release
echo "==> Done: target/release/easy-quest"
ls -lh target/release/easy-quest