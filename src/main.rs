//! buriburichess: animated splash, title menu and playable chess board.

mod ai;
mod anim;
mod audio;
mod game;
mod puzzle;
mod storage;
mod ui;

use macroquad::conf::{Conf, UpdateTrigger};
use macroquad::input::{KeyCode, is_key_pressed};
use macroquad::miniquad::conf::{Conf as MiniquadConf, Platform};
use macroquad::miniquad::window::schedule_update;
use macroquad::time::get_time;
use macroquad::window::{clear_background, next_frame, screen_height, screen_width};
use shakmaty::Color as PieceColor;

use crate::anim::{Animations, MoveAnimation, SCREEN_FADE, SplashTween, ease_in_out_sine};
use crate::game::Game;
use crate::puzzle::{Decision, PuzzleRunner, REPLY_DELAY, Status, TAKEBACK_DELAY};
use crate::ui::a11y::{Command, ScreenReader, Snapshot, square_at};
use crate::ui::board::{BoardLayout, BoardTurnRenderer, PROMOTION_ROLES};
use crate::ui::editor::EditorState;
use crate::ui::input::{CommitOutcome, InputState};
use crate::ui::panel::{self, Mode, PanelAction, PuzzleView};
use crate::ui::pieces::PieceSprites;
use crate::ui::splash::{SplashAssets, any_input, draw_splash, draw_title};
use crate::ui::text;
use crate::ui::theme;

/// The screen on display. All variants are plain data so the event loop can
/// copy the state instead of holding borrows across a frame.
#[derive(Clone, Copy)]
enum Screen {
    /// Wiggling pawn mascot splash.
    Splash(SplashTween),
    /// Crossfade from the splash into the title menu.
    ToTitle { born: f64, tween: SplashTween },
    /// Minimal title menu waiting for input to start the game.
    Title,
    /// Fade the title out before opening the board.
    ToGame { born: f64 },
    /// Playable game, including the in-game status overlay.
    Game,
}

/// Window and event-loop configuration.
///
/// The blocking event loop keeps idle CPU near zero. `key_down` wakes it for
/// any key so the splash and title can be dismissed without a specific key;
/// `schedule_update` keeps frames flowing while a screen is animating.
fn window_conf() -> Conf {
    let miniquad_conf = MiniquadConf {
        window_title: "buriburichess".to_string(),
        window_width: 900,
        window_height: 760,
        window_resizable: true,
        platform: Platform {
            blocking_event_loop: true,
            linux_wm_class: "buriburichess",
            ..Platform::default()
        },
        ..MiniquadConf::default()
    };

    Conf {
        miniquad_conf,
        update_on: Some(UpdateTrigger {
            key_down: true,
            mouse_down: true,
            mouse_up: true,
            mouse_motion: true,
            mouse_wheel: false,
            touch: true,
            ..Default::default()
        }),
        ..Conf::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let sprites = match PieceSprites::load() {
        Ok(sprites) => sprites,
        Err(error) => {
            show_error(format!("could not load piece sprites: {error:?}")).await;
            return;
        }
    };
    let logos = match SplashAssets::load() {
        Ok(logos) => logos,
        Err(error) => {
            show_error(format!("could not load splash logos: {error:?}")).await;
            return;
        }
    };
    if let Err(error) = text::load() {
        show_error(format!("could not load UI font: {error:?}")).await;
        return;
    }

    let mut game = Game::new();
    let mut input = InputState::new();
    let mut animations = Animations::new();
    let mut screen = Screen::Splash(SplashTween::new(get_time()));
    let mut reader = ScreenReader::new();
    let mut board_flipped = false;
    let mut turn_renderer = BoardTurnRenderer::new();
    let mut pending_commands: Vec<Command> = Vec::new();
    let mut mode = Mode::Play;
    let mut editor = EditorState::new();
    let mut puzzle = PuzzleRunner::new(0);
    let mut menu_open = false;
    let mut pending_reply_at: Option<f64> = None;
    let mut takeback_at: Option<f64> = None;
    let mut saved_game: Option<(Game, bool)> = None;

    loop {
        let now = get_time();
        let mut animating = true;
        let commands = reader.take_commands();
        pending_commands.extend(commands.iter().copied());

        match screen {
            Screen::Splash(tween) => {
                let skip =
                    tween.finished(now) || any_input() || commands.contains(&Command::Dismiss);
                if skip {
                    screen = Screen::ToTitle { born: now, tween };
                }
                clear_background(theme::SPLASH_BG);
                draw_splash(&logos, &tween, now, 1.0);
            }
            Screen::ToTitle { born, tween } => {
                let t = fade(now, born);
                clear_background(theme::SPLASH_BG);
                draw_splash(&logos, &tween, now, 1.0 - t);
                draw_title(&logos, now, t);
                if t >= 1.0 {
                    screen = Screen::Title;
                }
            }
            Screen::Title => {
                let skip = any_input() || commands.contains(&Command::Dismiss);
                if skip {
                    screen = Screen::ToGame { born: now };
                }
                clear_background(theme::SPLASH_BG);
                draw_title(&logos, now, 1.0);
            }
            Screen::ToGame { born } => {
                let t = fade(now, born);
                clear_background(theme::SPLASH_BG);
                draw_title(&logos, now, 1.0 - t);
                if t >= 1.0 {
                    screen = Screen::Game;
                }
            }
            Screen::Game => {
                let (width, height) = (screen_width(), screen_height());
                let mut layout = match mode {
                    Mode::Editor => BoardLayout::new_editor(width, height, board_flipped),
                    Mode::Play | Mode::Analysis | Mode::Puzzle => {
                        BoardLayout::new_with_panel(width, height, board_flipped)
                    }
                };

                if is_key_pressed(KeyCode::Tab) {
                    let target = mode.next();
                    let started = apply_mode_change(
                        mode,
                        target,
                        &mut game,
                        &mut board_flipped,
                        &mut saved_game,
                        &mut editor,
                        &mut animations,
                        &mut input,
                        &mut pending_commands,
                        &mut puzzle,
                        &mut pending_reply_at,
                        &mut takeback_at,
                        now,
                    );
                    mode = target;
                    menu_open = false;
                    layout = match mode {
                        Mode::Editor => BoardLayout::new_editor(width, height, board_flipped),
                        Mode::Play | Mode::Analysis | Mode::Puzzle => {
                            BoardLayout::new_with_panel(width, height, board_flipped)
                        }
                    };
                    if started {
                        animate_last_move(&game, &layout, &mut animations, now);
                    }
                }

                if is_key_pressed(KeyCode::R) && mode != Mode::Editor {
                    if mode == Mode::Puzzle {
                        pending_reply_at = None;
                        takeback_at = None;
                        if start_puzzle(&mut puzzle, &mut game, &mut animations, &mut input, now) {
                            board_flipped = puzzle.solver_color() == PieceColor::Black;
                            layout = BoardLayout::new_with_panel(width, height, board_flipped);
                            animate_last_move(&game, &layout, &mut animations, now);
                        }
                    } else {
                        input.restart(&mut game, &mut animations);
                    }
                    pending_commands.clear();
                }

                // Delayed puzzle transitions must wake the blocking loop.
                if let Some(at) = takeback_at
                    && now >= at
                {
                    takeback_at = None;
                    game.go_end();
                    game.truncate_last();
                    animations.clear();
                    input.clear();
                    puzzle.take_back(now);
                }
                if let Some(at) = pending_reply_at
                    && now >= at
                {
                    pending_reply_at = None;
                    if puzzle.play_reply(&mut game).is_ok() {
                        animate_last_move(&game, &layout, &mut animations, now);
                        if game.is_check() {
                            animations.check(now);
                        }
                        if game.is_checkmate() {
                            animations.shake(now);
                        }
                        input.clear();
                    }
                }

                let puzzle_view = (mode == Mode::Puzzle).then(|| puzzle_view(&puzzle, now));
                let panel_action =
                    panel::handle_click(&game, &layout, mode, puzzle_view, menu_open);

                match mode {
                    Mode::Editor => {
                        if is_key_pressed(KeyCode::C) {
                            editor.clear();
                        }
                        if is_key_pressed(KeyCode::S) {
                            editor.reset_start();
                        }
                        if is_key_pressed(KeyCode::T) {
                            editor.toggle_turn();
                        }
                        if is_key_pressed(KeyCode::Enter) {
                            match Game::from_editor(editor.board().clone(), editor.turn()) {
                                Ok(next) => {
                                    game = next;
                                    mode = Mode::Play;
                                    animations.clear();
                                    input.clear();
                                    board_flipped = false;
                                    pending_commands.clear();
                                    menu_open = false;
                                }
                                Err(error) => editor.message = Some(error),
                            }
                        }
                        editor.handle_click(&layout);
                        clear_background(theme::BACKGROUND);
                        layout.draw_editor(editor.board(), &sprites);
                        draw_mode_bar(mode, &game, now);
                        editor.draw(&sprites, &layout);
                        animating = false;
                    }
                    Mode::Play | Mode::Analysis | Mode::Puzzle => {
                        let mut puzzle_started = false;
                        if let Some(action) = panel_action {
                            match action {
                                PanelAction::Jump(ply) => {
                                    game.go_to(ply);
                                    input.clear();
                                    pending_commands.clear();
                                }
                                PanelAction::First => {
                                    game.go_start();
                                    input.clear();
                                }
                                PanelAction::Prev => {
                                    game.go_back();
                                    input.clear();
                                }
                                PanelAction::Next => {
                                    game.go_forward();
                                    input.clear();
                                }
                                PanelAction::Last => {
                                    game.go_end();
                                    input.clear();
                                }
                                PanelAction::Menu => menu_open = !menu_open,
                                PanelAction::SelectMode(choice) => {
                                    let started = apply_mode_change(
                                        mode,
                                        choice,
                                        &mut game,
                                        &mut board_flipped,
                                        &mut saved_game,
                                        &mut editor,
                                        &mut animations,
                                        &mut input,
                                        &mut pending_commands,
                                        &mut puzzle,
                                        &mut pending_reply_at,
                                        &mut takeback_at,
                                        now,
                                    );
                                    mode = choice;
                                    menu_open = false;
                                    layout = match mode {
                                        Mode::Editor => {
                                            BoardLayout::new_editor(width, height, board_flipped)
                                        }
                                        Mode::Play | Mode::Analysis | Mode::Puzzle => {
                                            BoardLayout::new_with_panel(
                                                width,
                                                height,
                                                board_flipped,
                                            )
                                        }
                                    };
                                    if started {
                                        puzzle_started = true;
                                    }
                                }
                                PanelAction::Hint => {
                                    puzzle.get_hint(now);
                                }
                                PanelAction::Solution => {
                                    pending_reply_at = None;
                                    takeback_at = None;
                                    if puzzle.show_solution(&mut game, now).is_ok() {
                                        animations.clear();
                                        input.clear();
                                        if game.is_check() {
                                            animations.check(now);
                                        }
                                        if game.is_checkmate() {
                                            animations.shake(now);
                                        }
                                    }
                                }
                                PanelAction::NextPuzzle => {
                                    puzzle = puzzle.next();
                                    pending_reply_at = None;
                                    takeback_at = None;
                                    puzzle_started = start_puzzle(
                                        &mut puzzle,
                                        &mut game,
                                        &mut animations,
                                        &mut input,
                                        now,
                                    );
                                }
                            }
                        }
                        if puzzle_started {
                            board_flipped = puzzle.solver_color() == PieceColor::Black;
                            layout = BoardLayout::new_with_panel(width, height, board_flipped);
                            animate_last_move(&game, &layout, &mut animations, now);
                        }

                        let arrows_navigate = mode == Mode::Analysis && !input.is_promoting();
                        let board_move_paused = animations.board_turning(now)
                            || pending_reply_at.is_some()
                            || takeback_at.is_some()
                            || (mode == Mode::Puzzle && puzzle.status() != Status::YourTurn);
                        let nav_allowed = !animations.board_turning(now)
                            && pending_reply_at.is_none()
                            && takeback_at.is_none()
                            && (mode != Mode::Puzzle || puzzle.nav_enabled());

                        if !input.is_promoting() && nav_allowed {
                            let mut navigated = false;
                            if is_key_pressed(KeyCode::Comma)
                                || (arrows_navigate && is_key_pressed(KeyCode::Left))
                            {
                                navigated = game.go_back() || navigated;
                            }
                            if is_key_pressed(KeyCode::Period)
                                || (arrows_navigate && is_key_pressed(KeyCode::Right))
                            {
                                navigated = game.go_forward() || navigated;
                            }
                            if is_key_pressed(KeyCode::Home) {
                                game.go_start();
                                navigated = true;
                            }
                            if is_key_pressed(KeyCode::End) {
                                game.go_end();
                                navigated = true;
                            }
                            if navigated {
                                input.clear();
                                pending_commands.clear();
                            }
                        }

                        let queued = std::mem::take(&mut pending_commands);
                        for command in queued {
                            match command {
                                Command::Dismiss => {}
                                Command::Restart => {
                                    if mode == Mode::Puzzle {
                                        pending_reply_at = None;
                                        takeback_at = None;
                                        let started = start_puzzle(
                                            &mut puzzle,
                                            &mut game,
                                            &mut animations,
                                            &mut input,
                                            now,
                                        );
                                        if started {
                                            board_flipped =
                                                puzzle.solver_color() == PieceColor::Black;
                                            layout = BoardLayout::new_with_panel(
                                                width,
                                                height,
                                                board_flipped,
                                            );
                                            animate_last_move(&game, &layout, &mut animations, now);
                                        }
                                    } else {
                                        input.restart(&mut game, &mut animations);
                                    }
                                }
                                Command::Square(index) if !board_move_paused => {
                                    let wrong = if mode == Mode::Puzzle {
                                        input.activate_square_filtered(
                                            square_at(index),
                                            &mut game,
                                            &layout,
                                            &mut animations,
                                            now,
                                            |probe, from, to, promotion| {
                                                judge_move(
                                                    &mut puzzle,
                                                    &mut pending_reply_at,
                                                    &mut takeback_at,
                                                    now,
                                                    probe,
                                                    from,
                                                    to,
                                                    promotion,
                                                )
                                            },
                                        )
                                    } else {
                                        input.activate_square(
                                            square_at(index),
                                            &mut game,
                                            &layout,
                                            &mut animations,
                                            now,
                                        )
                                    };
                                    if wrong {
                                        input.clear();
                                    }
                                }
                                Command::Promote(index) if !board_move_paused => {
                                    let role = PROMOTION_ROLES
                                        [(index as usize).min(PROMOTION_ROLES.len() - 1)];
                                    let wrong = if mode == Mode::Puzzle {
                                        input.choose_promotion_filtered(
                                            role,
                                            &mut game,
                                            &layout,
                                            &mut animations,
                                            now,
                                            |probe, from, to, promotion| {
                                                judge_move(
                                                    &mut puzzle,
                                                    &mut pending_reply_at,
                                                    &mut takeback_at,
                                                    now,
                                                    probe,
                                                    from,
                                                    to,
                                                    promotion,
                                                )
                                            },
                                        )
                                    } else {
                                        input.choose_promotion(
                                            role,
                                            &mut game,
                                            &layout,
                                            &mut animations,
                                            now,
                                        );
                                        false
                                    };
                                    if wrong {
                                        input.clear();
                                    }
                                }
                                Command::Square(_) | Command::Promote(_) => {}
                                Command::CancelPromotion => input.cancel_promotion(),
                                Command::NavFirst if nav_allowed => {
                                    game.go_start();
                                    input.clear();
                                }
                                Command::NavPrev if nav_allowed => {
                                    game.go_back();
                                    input.clear();
                                }
                                Command::NavNext if nav_allowed => {
                                    game.go_forward();
                                    input.clear();
                                }
                                Command::NavLast if nav_allowed => {
                                    game.go_end();
                                    input.clear();
                                }
                                Command::NavFirst
                                | Command::NavPrev
                                | Command::NavNext
                                | Command::NavLast => {}
                                Command::Menu => menu_open = !menu_open,
                                Command::SelectMode(code) => {
                                    let choice = Mode::from_code(code);
                                    let started = apply_mode_change(
                                        mode,
                                        choice,
                                        &mut game,
                                        &mut board_flipped,
                                        &mut saved_game,
                                        &mut editor,
                                        &mut animations,
                                        &mut input,
                                        &mut pending_commands,
                                        &mut puzzle,
                                        &mut pending_reply_at,
                                        &mut takeback_at,
                                        now,
                                    );
                                    mode = choice;
                                    menu_open = false;
                                    layout = match mode {
                                        Mode::Editor => {
                                            BoardLayout::new_editor(width, height, board_flipped)
                                        }
                                        Mode::Play | Mode::Analysis | Mode::Puzzle => {
                                            BoardLayout::new_with_panel(
                                                width,
                                                height,
                                                board_flipped,
                                            )
                                        }
                                    };
                                    if started {
                                        puzzle_started = true;
                                    }
                                }
                                Command::PuzzleHint => {
                                    puzzle.get_hint(now);
                                }
                                Command::PuzzleSolution => {
                                    pending_reply_at = None;
                                    takeback_at = None;
                                    if puzzle.show_solution(&mut game, now).is_ok() {
                                        animations.clear();
                                        input.clear();
                                        if game.is_check() {
                                            animations.check(now);
                                        }
                                        if game.is_checkmate() {
                                            animations.shake(now);
                                        }
                                    }
                                }
                                Command::PuzzleNext => {
                                    puzzle = puzzle.next();
                                    pending_reply_at = None;
                                    takeback_at = None;
                                    let started = start_puzzle(
                                        &mut puzzle,
                                        &mut game,
                                        &mut animations,
                                        &mut input,
                                        now,
                                    );
                                    if started {
                                        puzzle_started = true;
                                    }
                                }
                            }
                        }
                        if puzzle_started {
                            board_flipped = puzzle.solver_color() == PieceColor::Black;
                            layout = BoardLayout::new_with_panel(width, height, board_flipped);
                            animate_last_move(&game, &layout, &mut animations, now);
                        }

                        if !board_move_paused && panel_action.is_none() {
                            let wrong = if mode == Mode::Puzzle {
                                input.update_filtered(
                                    &mut game,
                                    &layout,
                                    &mut animations,
                                    now,
                                    arrows_navigate,
                                    |probe, from, to, promotion| {
                                        judge_move(
                                            &mut puzzle,
                                            &mut pending_reply_at,
                                            &mut takeback_at,
                                            now,
                                            probe,
                                            from,
                                            to,
                                            promotion,
                                        )
                                    },
                                )
                            } else {
                                input.update(
                                    &mut game,
                                    &layout,
                                    &mut animations,
                                    now,
                                    arrows_navigate,
                                );
                                false
                            };
                            if wrong {
                                input.clear();
                            }
                        }
                        animations.update(now);

                        let wanted_flip = game.turn() == PieceColor::Black;
                        if !animations.board_turning(now)
                            && !animations.moves_busy(now)
                            && wanted_flip != board_flipped
                            && mode == Mode::Play
                        {
                            animations.turn(now);
                            board_flipped = wanted_flip;
                        }

                        let dragged = input.dragged_piece();
                        let mut view = input.view();
                        view.hint = puzzle_view.and_then(|_| puzzle.hint_active(now));
                        let turning = animations.board_turning(now);
                        // `board_flipped` is already the destination side, so the
                        // turn starts from the opposite (previous) orientation and
                        // rotates 180° to reach `board_flipped` in either direction.
                        let draw_flipped = if turning {
                            !board_flipped
                        } else {
                            board_flipped
                        };
                        let draw_layout = match mode {
                            Mode::Play | Mode::Analysis | Mode::Puzzle => {
                                BoardLayout::new_with_panel(width, height, draw_flipped)
                            }
                            Mode::Editor => BoardLayout::new_editor(width, height, draw_flipped),
                        }
                        .shifted(animations.shake_offset(now));

                        clear_background(theme::BACKGROUND);
                        if turning {
                            turn_renderer.draw(
                                &draw_layout,
                                &game,
                                &sprites,
                                view,
                                dragged.map(|(from, _)| from),
                                &animations,
                                now,
                                animations.turn_progress(now).unwrap_or(0.0) * std::f32::consts::PI,
                            );
                        } else {
                            draw_layout.draw(
                                &game,
                                &sprites,
                                view,
                                dragged.map(|(from, _)| from),
                                &animations,
                                now,
                            );
                            if let Some((from, pointer)) = dragged
                                && let Some(piece) = game.piece_at(from)
                            {
                                draw_layout.draw_piece_at(&sprites, pointer, piece);
                            }
                        }
                        panel::draw(&game, &draw_layout, &sprites, mode, puzzle_view, menu_open);
                        if mode != Mode::Puzzle {
                            ui::menu::draw(&game, &animations, now);
                        }
                        draw_mode_bar(mode, &game, now);
                        animating = animations.busy(now)
                            || pending_reply_at.is_some()
                            || takeback_at.is_some()
                            || puzzle_view
                                .is_some_and(|view| !view.message.is_empty() || view.hint_active);
                    }
                }
            }
        }

        let snapshot = match screen {
            Screen::Splash(_) => Snapshot::first_run(true),
            Screen::ToTitle { .. } | Screen::Title | Screen::ToGame { .. } => {
                Snapshot::first_run(false)
            }
            Screen::Game => Snapshot {
                puzzle_status: puzzle_status_code(mode, puzzle.status()),
                puzzle_message: puzzle_view(&puzzle, now).message,
                puzzle_title: if mode == Mode::Puzzle {
                    puzzle.puzzle().title
                } else {
                    ""
                },
                puzzle_hint: puzzle.hint_active(now).is_some(),
                menu_open,
                ..Snapshot::board(&game, &input, mode.code())
            },
        };
        reader.update(snapshot);

        if animating {
            schedule_update();
        }
        next_frame().await;
    }
}

/// Builds the prompt-card view of the current puzzle.
fn puzzle_view(runner: &PuzzleRunner, now: f64) -> PuzzleView {
    PuzzleView {
        solver: runner.solver_color(),
        message: runner.message(now),
        status: runner.status(),
        index: runner.index(),
        count: runner.count(),
        hint_active: runner.hint_active(now).is_some(),
    }
}

fn puzzle_status_code(mode: Mode, status: Status) -> u8 {
    if mode != Mode::Puzzle {
        return crate::ui::a11y::PUZZLE_NONE;
    }
    match status {
        Status::YourTurn => crate::ui::a11y::PUZZLE_YOUR_TURN,
        Status::AwaitingReply => crate::ui::a11y::PUZZLE_AWAITING_REPLY,
        Status::WrongMove => crate::ui::a11y::PUZZLE_WRONG_MOVE,
        Status::Solved => crate::ui::a11y::PUZZLE_SOLVED,
        Status::Solution => crate::ui::a11y::PUZZLE_SOLUTION,
    }
}

/// Judges a candidate puzzle move and schedules its delayed follow-up.
#[allow(clippy::too_many_arguments)]
fn judge_move(
    puzzle: &mut PuzzleRunner,
    pending_reply_at: &mut Option<f64>,
    takeback_at: &mut Option<f64>,
    now: f64,
    probe: &Game,
    from: shakmaty::Square,
    to: shakmaty::Square,
    promotion: Option<shakmaty::Role>,
) -> CommitOutcome {
    match puzzle.evaluate(probe, from, to, promotion) {
        Decision::Correct { mate } => {
            puzzle.accept_correct(now, mate);
            if puzzle.status() == Status::AwaitingReply {
                *pending_reply_at = Some(now + REPLY_DELAY);
            }
            CommitOutcome::Allow
        }
        Decision::Wrong => {
            puzzle.reject_wrong(now);
            *takeback_at = Some(now + TAKEBACK_DELAY);
            CommitOutcome::Wrong
        }
        Decision::Illegal | Decision::Ignored => CommitOutcome::Reject,
    }
}

/// Loads `runner`'s puzzle, playing the opponent's automatic first move.
fn start_puzzle(
    runner: &mut PuzzleRunner,
    game: &mut Game,
    animations: &mut Animations,
    input: &mut InputState,
    now: f64,
) -> bool {
    if runner.start(game, now).is_err() {
        return false;
    }
    animations.clear();
    input.clear();
    true
}

/// Applies a mode change, preserving the ordinary game across Puzzle mode.
#[allow(clippy::too_many_arguments)]
fn apply_mode_change(
    current: Mode,
    target: Mode,
    game: &mut Game,
    board_flipped: &mut bool,
    saved_game: &mut Option<(Game, bool)>,
    editor: &mut EditorState,
    animations: &mut Animations,
    input: &mut InputState,
    pending_commands: &mut Vec<Command>,
    puzzle: &mut PuzzleRunner,
    pending_reply_at: &mut Option<f64>,
    takeback_at: &mut Option<f64>,
    now: f64,
) -> bool {
    if target == Mode::Puzzle && current != Mode::Puzzle {
        *saved_game = Some((game.clone(), *board_flipped));
    }
    let started = switch_mode(
        target,
        game,
        editor,
        animations,
        input,
        pending_commands,
        puzzle,
        pending_reply_at,
        takeback_at,
        now,
    );
    if current == Mode::Puzzle && target != Mode::Puzzle {
        if let Some((saved, flip)) = saved_game.take() {
            *game = saved;
            *board_flipped = flip;
        }
        if target == Mode::Editor {
            *editor = EditorState::from_game(game.board().clone(), game.turn());
        }
    }
    if started {
        *board_flipped = puzzle.solver_color() == PieceColor::Black;
    }
    started
}

/// Switches mode, preparing editor/puzzle state and clearing pending timers.
/// Returns true when a puzzle was started and its first move needs animating.
#[allow(clippy::too_many_arguments)]
fn switch_mode(
    target: Mode,
    game: &mut Game,
    editor: &mut EditorState,
    animations: &mut Animations,
    input: &mut InputState,
    pending_commands: &mut Vec<Command>,
    puzzle: &mut PuzzleRunner,
    pending_reply_at: &mut Option<f64>,
    takeback_at: &mut Option<f64>,
    now: f64,
) -> bool {
    animations.clear();
    pending_commands.clear();
    input.clear();
    *pending_reply_at = None;
    *takeback_at = None;
    if target == Mode::Puzzle {
        start_puzzle(puzzle, game, animations, input, now)
    } else {
        if target == Mode::Editor {
            *editor = EditorState::from_game(game.board().clone(), game.turn());
        }
        false
    }
}

/// Queues a slide for the last move played into `game` (scripted puzzle moves).
fn animate_last_move(game: &Game, layout: &BoardLayout, animations: &mut Animations, now: f64) {
    let Some(move_) = game.last_move() else {
        return;
    };
    let landing = match move_.castling_side() {
        Some(side) => side.king_to(!game.turn()),
        None => move_.to(),
    };
    let from = move_.from().unwrap_or(landing);
    if let Some(piece) = game.piece_at(landing) {
        animations.push(MoveAnimation::new(
            piece,
            layout.center(from),
            layout.center(landing),
            landing,
            None,
            now,
        ));
    }
}

fn draw_mode_bar(mode: Mode, game: &Game, _now: f64) {
    let scale = theme::text_scale();
    let text = format!(
        "{}  |  Tab: mode  |  ply {}/{}",
        mode.name(),
        game.ply(),
        game.ply_count().saturating_sub(1)
    );
    let size = 14.0 * scale;
    let width = text::measure(&text, size);
    text::draw(
        &text,
        screen_width() - width - 16.0 * scale,
        26.0 * scale,
        size,
        theme::MUTED,
    );
    if mode == Mode::Editor {
        let hint = "Editor: Enter play position";
        text::draw(
            hint,
            24.0 * scale,
            screen_height() - 18.0 * scale,
            13.0 * scale,
            theme::MUTED,
        );
    }
}

/// Normalized 0..1 progress of a screen transition.
fn fade(now: f64, born: f64) -> f32 {
    ease_in_out_sine(((now - born) / SCREEN_FADE as f64) as f32)
}

/// Shows a startup failure in the window instead of leaving a blank canvas.
async fn show_error(message: String) {
    eprintln!("{message}");
    let start = get_time();
    loop {
        clear_background(theme::SPLASH_BG);
        let scale = theme::text_scale();
        let size = 20.0 * scale;
        let detail = format!("buriburichess could not start: {message}");
        let detail_width = text::measure(&detail, size);
        text::draw(
            &detail,
            (screen_width() - detail_width) * 0.5,
            screen_height() * 0.5,
            size,
            theme::TEXT,
        );
        let hint = "Press any key or click to close";
        let hint_size = 14.0 * scale;
        let hint_width = text::measure(hint, hint_size);
        text::draw(
            hint,
            (screen_width() - hint_width) * 0.5,
            screen_height() * 0.5 + 32.0 * scale,
            hint_size,
            theme::MUTED,
        );
        if any_input() || get_time() - start > 12.0 {
            break;
        }
        schedule_update();
        next_frame().await;
    }
}
