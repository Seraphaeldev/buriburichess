<p align="center">
  <img src="assets/branding/buriburichess-logo.svg" alt="buriburichess logo" width="280">
</p>

# buriburichess

[![Build](https://github.com/Seraphaeldev/buriburichess/actions/workflows/build.yml/badge.svg)](https://github.com/Seraphaeldev/buriburichess/actions/workflows/build.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

A lightweight, animated desktop chess game written in Rust.

## Features

- Local two-player chess on one machine
- Legal move validation, check/checkmate, draws, and promotion via [`shakmaty`](https://crates.io/crates/shakmaty)
- Animated board and pieces rendered with [`macroquad`](https://crates.io/crates/macroquad)
- Stable board orientation: puzzles orient to the solver's side; no per-turn rotation
- Always-visible SAN move list beside the board with click-to-jump and back/forward/start/end navigation
- Five built-in puzzles in Lichess FEN + UCI format, with hints, solution reveal and immediate-mate acceptance
- Board editor for placing pieces, setting the side to move, and playing from a position
- Dark Lichess-style layout with an embedded subset font (IBM Plex Sans, SIL OFL 1.1)
- Mouse and keyboard controls (keyboard-only play supported)
- Screen-reader accessibility tree via AccessKit (AT-SPI on Linux, NSAccessibility on macOS)
- Small release build with embedded assets (no runtime asset directory)

## Platforms

- Linux
- macOS (Apple Silicon and Intel)

## Requirements

- Rust stable toolchain (`edition = 2024`)
- Linux build/runtime libraries: X11, Xcursor, Xi, Xinerama, and ALSA (see [`packaging/README.md`](packaging/README.md))

## Run

```sh
cargo run --release
```

## Controls

- **Mouse:** click a piece, then a destination square (or drag and drop); click a move-list row to jump to it
- **Keyboard:** arrow keys move focus, `Enter`/`Space` selects or moves, `Esc` clears selection, `R` restarts the game or puzzle
- **Promotion:** choose queen/rook/bishop/knight with the mouse or keys `1`–`4`
- **Modes:** `Tab` cycles Play / Analysis / Puzzle / Editor; the **Menu** button in the nav bar selects a mode directly
- **Move list:** `,`/`.` step through moves and `Home`/`End` jump to start/end in Play and Analysis; in Analysis `Left`/`Right` also step (instead of moving board focus)
- **Puzzle:** the opponent's first move plays automatically; use **Get a hint** (`H`), **View the solution** (`V`) and **Next puzzle** (`N`) in the prompt card or with the keyboard (also exposed to screen readers). Wrong moves show "Try again" and are taken back; any immediate checkmate is accepted.
- **Editor:** click a palette piece or `X`, then a square; `C` clear, `S` start position, `T` side to move, `Enter` play from the position

## Build

```sh
cargo fmt -- --check
cargo test --locked
cargo clippy --all-targets -- -D warnings
cargo build --release --locked
```

The release profile is tuned for a small binary (`lto = "thin"`, `panic = "abort"`, `strip = true`).

## Accessibility

A screen-reader tree is published with AccessKit. On Linux it is exposed over
AT-SPI (Orca). On macOS, VoiceOver attachment is best-effort because macroquad
shows and focuses its canvas before game code runs, while AccessKit's
subclassing adapter prefers earlier installation. When attachment is not
possible, the game remains fully playable without the screen-reader tree.

## Packaging

See [`packaging/README.md`](packaging/README.md) for the Linux installer,
Arch `PKGBUILD`, and macOS `.app` bundling instructions.

## License

Licensed under the [Apache License 2.0](LICENSE).
