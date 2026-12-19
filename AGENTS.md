# AGENTS.md: buriburichess

A lightweight, animated desktop chess game written in Rust.
Follow this file in every session. If a request conflicts with it, ask before deviating.

## Project goals
- Name: **buriburichess**
- Platforms: Arch Linux and macOS (Apple Silicon + Intel). No Windows work.
- Must run well on 4 GB RAM machines.
- Targets: release binary under ~10 MB, runtime RAM under ~100 MB, near-zero CPU when idle.
- Modes: Player vs AI (choose color and difficulty) and local Two Player.
- Style: clean, cartoony pieces and UI, smooth animations.

## Stack (do not swap without asking)
| Concern | Choice |
|---|---|
| Language | Stable Rust |
| Window, rendering, input, audio | `macroquad` |
| Chess rules, move generation, FEN/SAN/PGN | `shakmaty` |
| AI | Custom minimax + alpha-beta, iterative deepening, on top of shakmaty |
| Settings and saves | `serde` + `toml`; games saved as PGN |
| Optional later | Stockfish via UCI child process (only if installed) |

Hard rules:
- Do NOT use Bevy, SDL2, or GTK.
- Do NOT hand-write chess rules. Always use shakmaty for legality, check, mate, stalemate and draws.
- Keep the dependency tree small. Justify every new crate before adding it.
- Before using macroquad or shakmaty APIs, check the current docs for the installed version. Never guess method names.

## Architecture
```
buriburichess/
├── Cargo.toml
├── AGENTS.md
├── assets/            # pieces, sounds, fonts
├── packaging/         # PKGBUILD, .desktop, macOS bundle metadata
└── src/
    ├── main.rs        # window setup, main loop
    ├── game.rs        # game state, turn flow (wraps shakmaty)
    ├── ai.rs          # search and evaluation
    ├── anim.rs        # tweens, easing, animation queue
    ├── audio.rs
    ├── storage.rs     # settings, PGN save/load
    └── ui/
        ├── board.rs   # board and piece rendering
        ├── input.rs   # drag and click handling
        ├── menu.rs    # main menu, settings
        └── theme.rs   # colors, board styles
```

Separation rules:
- `game.rs` and `ai.rs` contain NO rendering, windowing, or audio code, so they can be unit tested.
- UI code reads game state and sends moves in; it never implements chess logic.

## AI
- Minimax with alpha-beta pruning, iterative deepening, move ordering (captures first, MVV-LVA), and a simple evaluation of material plus piece-square tables.
- Transposition table capped at about 32 MB.
- Difficulty (Easy / Medium / Hard) maps to max depth and time limit. Easy should include a little randomness so it is beatable.
- The AI runs on a worker thread and returns results over a channel. The UI thread must never block on search.

## Animation
- Small tween module in `anim.rs` with easing functions. No per-frame allocations.
- Piece slide: 200 to 300 ms, ease-out-cubic.
- Capture: captured piece fades and shrinks as the capturer arrives.
- Check: king highlight pulse. Checkmate: "BURI BURI!" banner plus short screen shake.
- Legal-move dots fade in, hovered piece lifts slightly, promotion picker pops open.
- Redraw only while animating or on input. Cap at 60 FPS.

## Performance rules
- Load assets once at startup into textures. No loading inside the frame loop.
- Avoid heap allocation in the per-frame path.
- Keep sound files small (OGG or WAV, short clips).
- Release profile in `Cargo.toml`:
  ```toml
  [profile.release]
  opt-level = 3
  lto = "thin"
  codegen-units = 1
  panic = "abort"
  strip = true
  ```

## Code style
- Run `cargo fmt` and `cargo clippy -- -D warnings` before finishing any task.
- No `unwrap()` or `expect()` in game logic paths. Use proper error handling, except where a failure is truly impossible.
- Small functions, clear names, doc comments on public items.
- No unsafe code unless unavoidable, and then comment why.

## Testing
- Unit tests for `game.rs` and `ai.rs`.
- Perft counts for move generation sanity (start position, plus Kiwipete and other standard test positions).
- AI puzzles: mate-in-1 and mate-in-2 positions the AI must solve at Medium and above.
- Tests must run headless with no window.

## Workflow
Work in milestones. Finish one, build it, and stop so the user can run it.
1. Window, board, pieces, drag and click moves.
2. shakmaty rules wired in: legal-move highlights, castling, en passant, promotion picker, game-end detection.
3. Animations.
4. AI on a worker thread with difficulty levels.
5. Sounds, menu, settings, move list, undo, PGN save/load.
6. Packaging and CI.

After each milestone:
- Run `cargo build --release` and fix all errors and warnings.
- Tell the user how to run it and what to test.
- Do not start the next milestone until asked.

## Packaging (milestone 6)
- Arch: `PKGBUILD`, `.desktop` file, and icon in `packaging/`.
- macOS: `cargo-bundle` config producing a `.app`, with notes for building `aarch64-apple-darwin` and `x86_64-apple-darwin`.
- CI: GitHub Actions matrix build for Linux and macOS.

## Out of scope for now
LAN or online multiplayer, Windows builds, and Stockfish integration. Do not start these unless asked.
