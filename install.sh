#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# Build first
echo "==> Building release binary..."
cargo build --release

BINARY="target/release/easy-quest"
INSTALL_DIR="${PREFIX:-/usr/local}/bin"
DEST="${INSTALL_DIR}/easy-quest"

echo "==> Installing to ${DEST}..."
install -Dm755 "${BINARY}" "${DEST}"
echo "==> Installed. Run: easy-quest"