#!/usr/bin/env bash
# Run on macOS. Produces target/buriburichess.app with no extra Cargo tools.
# Pass one or more Rust targets; with two Apple targets they are combined into
# a universal binary with lipo.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ICONSET="$ROOT/packaging/icons/macos/buriburichess.iconset"
HOST="$(rustc -vV | sed -n 's/^host: //p')"

targets=("$@")
if [ "${#targets[@]}" -eq 0 ]; then
  targets=("$HOST")
fi

paths=()
for target in "${targets[@]}"; do
  cargo build --release --target "$target" --manifest-path "$ROOT/Cargo.toml"
  paths+=("$ROOT/target/$target/release/buriburichess")
done

if [ "${#paths[@]}" -eq 1 ]; then
  binary="${paths[0]}"
else
  universal="$ROOT/target/universal-apple-darwin/release"
  mkdir -p "$universal"
  binary="$universal/buriburichess"
  lipo -create -output "$binary" "${paths[@]}"
fi

app="$ROOT/target/buriburichess.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m755 "$binary" "$app/Contents/MacOS/buriburichess"
install -m644 "$ROOT/packaging/macos/Info.plist" "$app/Contents/Info.plist"
iconutil -c icns "$ICONSET" -o "$app/Contents/Resources/buriburichess.icns"

printf 'Built %s\n' "$app"
