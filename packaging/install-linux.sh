#!/usr/bin/env bash
# Installs buriburichess into the current user's XDG directories.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# Cargo resolves a relative CARGO_TARGET_DIR from the current directory, so
# make the path absolute before passing it explicitly below.
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR="$PWD/$TARGET_DIR" ;;
esac

cargo build --release --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR"

install -Dm755 "$TARGET_DIR/release/buriburichess" "$BIN_DIR/buriburichess"

for size in 16 32 48 64 128 256 512; do
  install -Dm644 \
    "$ROOT/packaging/icons/hicolor/${size}x${size}/apps/buriburichess.png" \
    "$DATA_DIR/icons/hicolor/${size}x${size}/apps/buriburichess.png"
done

mkdir -p "$DATA_DIR/applications"

# Use an absolute, properly escaped Exec path so the launcher works even when
# ~/.local/bin is not on the session PATH or the path contains spaces.
DESKTOP_EXE="$BIN_DIR/buriburichess" awk '
  BEGIN {
    q = ENVIRON["DESKTOP_EXE"]
    gsub(/\\/, "\\\\", q)
    gsub(/"/, "\\\"", q)
  }
  /^Exec=/ { print "Exec=\"" q "\""; next }
  { print }
' "$ROOT/packaging/buriburichess.desktop" \
  > "$DATA_DIR/applications/buriburichess.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DATA_DIR/applications" >/dev/null 2>&1 || true
fi

printf 'Installed %s to %s\n' "$BIN_DIR/buriburichess" "$DATA_DIR/applications/buriburichess.desktop"
