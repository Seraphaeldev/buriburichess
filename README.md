# buriburichess

A small, animated desktop chess game written in Rust.

- Platforms: Linux and macOS (no Windows build).
- Local two-player play on one machine.
- Chess rules (legality, check, mate, draws, promotion) are handled by [`shakmaty`](https://crates.io/crates/shakmaty).
- Rendering/input/windowing use [`macroquad`](https://crates.io/crates/macroquad).
- Screen-reader tree is published with AccessKit (AT-SPI on Linux, NSAccessibility on macOS).

## Run

```sh
cargo run --release
```

## Controls

- Mouse: click a piece, then a destination square (or drag and drop).
- Keyboard: arrow keys move focus, `Enter`/`Space` selects/moves, `Esc` clears selection, `R` restarts.
- Promotion: pick queen/rook/bishop/knight with the mouse or keys `1`-`4`.

## Accessibility

A screen-reader tree is published with AccessKit. On Linux it is exposed over
AT-SPI (Orca). On macOS, VoiceOver attachment is best-effort: macroquad shows
and focuses its canvas before game code runs, while AccessKit's subclassing
adapter prefers earlier installation. When attachment is not possible the game
remains fully playable, just without the screen-reader tree.

## Build

```sh
cargo fmt -- --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

The release profile is configured for a small binary (`lto = "thin"`, `panic = "abort"`, `strip = true`).

## Packaging

See [`packaging/README.md`](packaging/README.md) for the Arch PKGBUILD/desktop files and macOS `.app` bundling notes.

## License

GPL-3.0-or-later. See [`LICENSE`](LICENSE).
