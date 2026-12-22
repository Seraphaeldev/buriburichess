//! buriburichess: animated splash, title menu and playable chess board.

mod ai;
mod anim;
mod audio;
mod game;
mod storage;
mod ui;

use macroquad::conf::{Conf, UpdateTrigger};
use macroquad::input::{KeyCode, is_key_pressed};
use macroquad::miniquad::conf::{Conf as MiniquadConf, Platform};
use macroquad::miniquad::window::schedule_update;
use macroquad::text::{draw_text, measure_text};
use macroquad::time::get_time;
use macroquad::window::{clear_background, next_frame, screen_height, screen_width};
use shakmaty::Color as PieceColor;

use crate::anim::{Animations, SCREEN_FADE, SplashTween, ease_in_out_sine};
use crate::game::Game;
use crate::ui::a11y::{Command, ScreenReader, Snapshot, square_at};
use crate::ui::board::{BoardLayout, BoardTurnRenderer, PROMOTION_ROLES};
use crate::ui::editor::EditorState;
use crate::ui::input::InputState;
use crate::ui::pieces::PieceSprites;
use crate::ui::splash::{SplashAssets, any_input, draw_splash, draw_title};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Play,
    Analysis,
    Editor,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Play => "Play",
            Mode::Analysis => "Analysis",
            Mode::Editor => "Editor",
        }
    }

    fn next(self) -> Self {
        match self {
            Mode::Play => Mode::Analysis,
            Mode::Analysis => Mode::Editor,
            Mode::Editor => Mode::Play,
        }
    }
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

    loop {
        let now = get_time();
        let mut animating = true;
        let commands = reader.take_commands();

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
                if is_key_pressed(KeyCode::Tab) {
                    mode = mode.next();
                    editor = EditorState::from_game(game.board().clone(), game.turn());
                    animations.clear();
                    board_flipped = mode == Mode::Play && game.turn() == PieceColor::Black;
                    pending_commands.clear();
                    input.clear();
                }

                let (width, height) = (screen_width(), screen_height());
                let layout = match mode {
                    Mode::Play | Mode::Analysis => {
                        BoardLayout::new_with_sidebar(width, height, board_flipped)
                    }
                    Mode::Editor => BoardLayout::new_editor(width, height, board_flipped),
                };
                let input_paused = animations.board_turning(now);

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
                    Mode::Play | Mode::Analysis => {
                        pending_commands.extend(commands);
                        let arrows_navigate = mode == Mode::Analysis && !input.is_promoting();
                        if !input_paused {
                            if !input.is_promoting() {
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

                            for command in pending_commands.drain(..) {
                                match command {
                                    Command::Dismiss => {}
                                    Command::Restart => input.restart(&mut game, &mut animations),
                                    Command::Square(index) => input.activate_square(
                                        square_at(index),
                                        &mut game,
                                        &layout,
                                        &mut animations,
                                        now,
                                    ),
                                    Command::Promote(index) => input.choose_promotion(
                                        PROMOTION_ROLES
                                            [(index as usize).min(PROMOTION_ROLES.len() - 1)],
                                        &mut game,
                                        &layout,
                                        &mut animations,
                                        now,
                                    ),
                                    Command::CancelPromotion => input.cancel_promotion(),
                                }
                            }
                            input.update(&mut game, &layout, &mut animations, now, arrows_navigate);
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
                        let view = input.view();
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
                            Mode::Play | Mode::Analysis => {
                                BoardLayout::new_with_sidebar(width, height, draw_flipped)
                            }
                            Mode::Editor => BoardLayout::new_editor(width, height, draw_flipped),
                        }
                        .shifted(animations.shake_offset(now));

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
                            clear_background(theme::BACKGROUND);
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
                        ui::menu::draw(&game, &animations, now);
                        draw_mode_bar(mode, &game, now);
                        ui::analysis::draw(&game, &draw_layout, arrows_navigate);
                        animating = animations.busy(now);
                    }
                }
            }
        }

        let snapshot = match screen {
            Screen::Splash(_) => Snapshot::first_run(true),
            Screen::ToTitle { .. } | Screen::Title | Screen::ToGame { .. } => {
                Snapshot::first_run(false)
            }
            Screen::Game => Snapshot::board(&game, &input),
        };
        reader.update(snapshot);

        if animating {
            schedule_update();
        }
        next_frame().await;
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
    let width = measure_text(&text, None, size as u16, 1.0).width;
    draw_text(
        &text,
        screen_width() - width - 16.0 * scale,
        26.0 * scale,
        size,
        theme::MUTED,
    );
    if mode == Mode::Play || mode == Mode::Analysis {
        let hint = if mode == Mode::Analysis {
            "Analysis: Left/Right (or ,/.) step, Home/End jump"
        } else {
            "Play: ,/. step, Home/End jump"
        };
        draw_text(
            hint,
            24.0 * scale,
            screen_height() - 18.0 * scale,
            13.0 * scale,
            theme::MUTED,
        );
    }
    if mode == Mode::Editor {
        let hint = "Editor: Enter play position";
        draw_text(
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
        let detail_width = measure_text(&detail, None, size as u16, 1.0).width;
        draw_text(
            &detail,
            (screen_width() - detail_width) * 0.5,
            screen_height() * 0.5,
            size,
            theme::TEXT,
        );
        let hint = "Press any key or click to close";
        let hint_size = 14.0 * scale;
        let hint_width = measure_text(hint, None, hint_size as u16, 1.0).width;
        draw_text(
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
