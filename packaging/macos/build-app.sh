#!/usr/bin/env bash
# Run on macOS. Produces target/buriburichess.app with no extra Cargo tools.
# Pass one or more Rust targets; with two Apple targets they are combined into
# a universal binary with lipo.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ICONSET="$ROOT/packaging/icons/macos/buriburichess.iconset"
HOST="$(rustc -vV | sed -n 's/^host: //p')"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# Cargo resolves a relative CARGO_TARGET_DIR from the current directory, so
# make the path absolute before passing it explicitly below.
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR="$PWD/$TARGET_DIR" ;;
esac

targets=("$@")
if [ "${#targets[@]}" -eq 0 ]; then
  targets=("$HOST")
fi

paths=()
for target in "${targets[@]}"; do
  cargo build --release --target "$target" --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR"
  paths+=("$TARGET_DIR/$target/release/buriburichess")
done

if [ "${#paths[@]}" -eq 1 ]; then
  binary="${paths[0]}"
else
  universal="$TARGET_DIR/universal-apple-darwin/release"
  mkdir -p "$universal"
  binary="$universal/buriburichess"
  lipo -create -output "$binary" "${paths[@]}"
fi

# Resolve every input path before removing an older bundle, so a missing
# executable can never leave the user without their previous .app.
app="$ROOT/target/buriburichess.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m755 "$binary" "$app/Contents/MacOS/buriburichess"
install -m644 "$ROOT/packaging/macos/Info.plist" "$app/Contents/Info.plist"
iconutil -c icns "$ICONSET" -o "$app/Contents/Resources/buriburichess.icns"

printf 'Built %s\n' "$app"
