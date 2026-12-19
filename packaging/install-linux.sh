#!/usr/bin/env bash
# Installs buriburichess into the current user's XDG directories.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"

cargo build --release --manifest-path "$ROOT/Cargo.toml"

install -Dm755 "$ROOT/target/release/buriburichess" "$BIN_DIR/buriburichess"

for size in 16 32 48 64 128 256 512; do
  install -Dm644 \
    "$ROOT/packaging/icons/hicolor/${size}x${size}/apps/buriburichess.png" \
    "$DATA_DIR/icons/hicolor/${size}x${size}/apps/buriburichess.png"
done

# Use an absolute Exec path so the launcher works even if ~/.local/bin is not
# on the session PATH yet.
sed "s|^Exec=.*|Exec=${BIN_DIR}/buriburichess|" \
  "$ROOT/packaging/buriburichess.desktop" \
  > "$DATA_DIR/applications/buriburichess.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
fi

printf 'Installed %s to %s\n' "$BIN_DIR/buriburichess" "$DATA_DIR/applications/buriburichess.desktop"
