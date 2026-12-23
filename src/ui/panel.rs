//! Right-hand panel beside the board: move-list table, prompt card and nav bar.
//!
//! Everything here reads game state and returns plain actions; all chess rules
//! stay in `game.rs` and `puzzle.rs`.

use std::fmt::{self, Write as _};

use macroquad::color::WHITE;
use macroquad::input::{MouseButton, is_mouse_button_pressed, mouse_position};
use macroquad::math::{Rect, Vec2};
use macroquad::shapes::{draw_rectangle, draw_rectangle_lines};
use macroquad::texture::{DrawTextureParams, draw_texture_ex};
use macroquad::window::{screen_height, screen_width};
use shakmaty::{Color, Piece, Role};

use crate::game::Game;
use crate::puzzle::Status;
use crate::ui::board::BoardLayout;
use crate::ui::pieces::PieceSprites;
use crate::ui::text;
use crate::ui::theme;

/// The four board modes, cycled by Tab and selectable from the panel menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Play,
    Analysis,
    Puzzle,
    Editor,
}

impl Mode {
    /// Human-readable name for the mode bar and menu.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Play => "Play",
            Mode::Analysis => "Analysis",
            Mode::Puzzle => "Puzzle",
            Mode::Editor => "Editor",
        }
    }

    /// Next mode in the Tab cycle: Play -> Analysis -> Puzzle -> Editor.
    pub fn next(self) -> Self {
        match self {
            Mode::Play => Mode::Analysis,
            Mode::Analysis => Mode::Puzzle,
            Mode::Puzzle => Mode::Editor,
            Mode::Editor => Mode::Play,
        }
    }

    /// Index used by the accessibility snapshot (matches `a11y::MODE_*`).
    pub fn code(self) -> u8 {
        match self {
            Mode::Play => 0,
            Mode::Analysis => 1,
            Mode::Editor => 2,
            Mode::Puzzle => 3,
        }
    }

    /// Mode for an accessibility index (`a11y::MODE_*` order).
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Mode::Analysis,
            2 => Mode::Editor,
            3 => Mode::Puzzle,
            _ => Mode::Play,
        }
    }
}

/// Pure UI action produced by clicking the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    Jump(usize),
    First,
    Prev,
    Next,
    Last,
    Menu,
    SelectMode(Mode),
    Hint,
    Solution,
    NextPuzzle,
}

/// Puzzle information the prompt card and nav bar need to render.
#[derive(Clone, Copy)]
pub struct PuzzleView {
    pub solver: Color,
    pub message: &'static str,
    pub status: Status,
    pub index: usize,
    pub count: usize,
    pub hint_active: bool,
}

impl PuzzleView {
    /// True while history navigation is safe during a puzzle attempt.
    fn nav_enabled(self) -> bool {
        matches!(self.status, Status::Solved | Status::Solution)
    }
}

const HEADER_HEIGHT: f32 = 24.0;
const ROW_HEIGHT: f32 = 23.0;
const CARD_HEIGHT: f32 = 132.0;
const CARD_GAP: f32 = 8.0;
const NAV_HEIGHT: f32 = 40.0;
/// Room for the prompt heading/subtitle plus the three puzzle buttons.
const PUZZLE_BUTTONS_MIN_HEIGHT: f32 = 88.0;
/// Room for icon, heading and subtitle.
const CARD_HINT_MIN_HEIGHT: f32 = 60.0;
/// Room for the header plus the navigation hint line below it.
const CARD_NAV_HINT_MIN_HEIGHT: f32 = 74.0;
const ALL_MODES: [Mode; 4] = [Mode::Play, Mode::Analysis, Mode::Puzzle, Mode::Editor];
const PUZZLE_BUTTONS: [&str; 3] = ["Get a hint", "View the solution", "Next puzzle"];
const NAV_BUTTONS: [&str; 5] = ["|<", "<", ">", ">|", "Menu"];

/// Small stack-backed string so per-frame move-list labels do not allocate.
struct StackText {
    bytes: [u8; 96],
    len: usize,
}

impl StackText {
    fn new() -> Self {
        Self {
            bytes: [0; 96],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

impl fmt::Write for StackText {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let space = self.bytes.len() - self.len;
        let count = text.len().min(space);
        self.bytes[self.len..self.len + count].copy_from_slice(&text.as_bytes()[..count]);
        self.len += count;
        Ok(())
    }
}

fn scale() -> f32 {
    theme::text_scale()
}

fn bottom_height(scale: f32) -> f32 {
    (CARD_HEIGHT + CARD_GAP + NAV_HEIGHT + 6.0) * scale
}

fn list_rect_for(panel: Rect, scale: f32) -> Rect {
    Rect::new(
        panel.x,
        panel.y,
        panel.w,
        (panel.h - bottom_height(scale)).max(0.0),
    )
}

fn nav_height(panel_h: f32, scale: f32) -> f32 {
    (NAV_HEIGHT * scale).min(panel_h)
}

fn card_rect_for(panel: Rect, scale: f32) -> Rect {
    let bottom = bottom_height(scale).min(panel.h);
    Rect::new(
        panel.x,
        panel.y + panel.h - bottom,
        panel.w,
        (bottom - nav_height(panel.h, scale)).max(0.0),
    )
}

fn nav_rect_for(panel: Rect, scale: f32) -> Rect {
    let h = nav_height(panel.h, scale);
    Rect::new(panel.x, panel.y + panel.h - h, panel.w, h)
}

fn list_rect(layout: &BoardLayout) -> Rect {
    list_rect_for(layout.panel_rect(), scale())
}

fn card_rect(layout: &BoardLayout) -> Rect {
    card_rect_for(layout.panel_rect(), scale())
}

fn nav_rect(layout: &BoardLayout) -> Rect {
    nav_rect_for(layout.panel_rect(), scale())
}

fn columns(rect: Rect, scale: f32) -> (f32, f32, f32) {
    (
        rect.x + 8.0 * scale,
        rect.x + 34.0 * scale,
        rect.x + rect.w * 0.56,
    )
}

fn row_height(scale: f32) -> f32 {
    ROW_HEIGHT * scale
}

fn starts_with_black(game: &Game) -> bool {
    game.mover_color(1) == Some(Color::Black)
}

fn move_row_count(game: &Game) -> usize {
    let moves = game.ply_count().saturating_sub(1);
    if moves == 0 {
        return 0;
    }
    if starts_with_black(game) {
        // Row 0 holds only Black's first move, with an empty White cell.
        1 + (moves - 1).div_ceil(2)
    } else {
        moves.div_ceil(2)
    }
}

fn row_plies(game: &Game, row: usize) -> (Option<usize>, Option<usize>) {
    let total = game.ply_count();
    if starts_with_black(game) {
        let black = row * 2 + 1;
        let white = (row > 0).then_some(row * 2);
        (
            white.filter(|ply| *ply < total),
            Some(black).filter(|ply| *ply < total),
        )
    } else {
        let white = row * 2 + 1;
        let black = white + 1;
        (
            Some(white).filter(|ply| *ply < total),
            Some(black).filter(|ply| *ply < total),
        )
    }
}

/// Scroll window for the move list, anchored to the latest rows.
fn scroll_window(game: &Game, rect: Rect, scale: f32) -> (usize, usize) {
    let header = HEADER_HEIGHT * scale;
    let max_rows = ((rect.h - header) / row_height(scale)).max(0.0) as usize;
    let row_count = move_row_count(game);
    (row_count.saturating_sub(max_rows), row_count)
}

/// Draws the whole panel: move list, prompt card and nav bar.
pub fn draw(
    game: &Game,
    layout: &BoardLayout,
    sprites: &PieceSprites,
    mode: Mode,
    puzzle: Option<PuzzleView>,
    menu_open: bool,
) {
    let scale = scale();
    let panel = layout.panel_rect();
    draw_rectangle(panel.x, panel.y, panel.w, panel.h, theme::PANEL);
    draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 1.0, theme::BORDER);

    draw_move_list(game, list_rect(layout), sprites, mode, scale);
    draw_prompt(card_rect(layout), game, sprites, mode, puzzle, scale);
    draw_nav(nav_rect(layout), puzzle, scale);
    if menu_open {
        draw_menu(panel, mode, scale);
    }
}

fn draw_move_list(game: &Game, rect: Rect, sprites: &PieceSprites, mode: Mode, scale: f32) {
    let header_h = HEADER_HEIGHT * scale;
    if rect.h <= header_h {
        return;
    }
    let (num_x, white_x, black_x) = columns(rect, scale);
    let row_h = row_height(scale);
    let text_size = 12.5 * scale;
    let (skipped, row_count) = scroll_window(game, rect, scale);

    draw_rectangle(rect.x, rect.y, rect.w, header_h, theme::CARD);
    text::draw(
        "#",
        num_x,
        rect.y + header_h * 0.72,
        11.0 * scale,
        theme::MUTED,
    );
    text::draw(
        "White",
        white_x,
        rect.y + header_h * 0.72,
        11.0 * scale,
        theme::MUTED,
    );
    text::draw(
        "Black",
        black_x,
        rect.y + header_h * 0.72,
        11.0 * scale,
        theme::MUTED,
    );

    for row in skipped..row_count {
        let (white_ply, black_ply) = row_plies(game, row);
        let y = rect.y + header_h + (row - skipped) as f32 * row_h;
        let base = if row % 2 == 0 {
            theme::PANEL
        } else {
            theme::PANEL_ALT
        };
        draw_rectangle(rect.x + 1.0, y, rect.w - 2.0, row_h, base);

        if mode != Mode::Puzzle {
            if Some(game.ply()) == white_ply {
                draw_rectangle(
                    white_x - 3.0 * scale,
                    y + 1.0,
                    black_x - white_x - 4.0 * scale,
                    row_h - 2.0,
                    theme::PANEL_ACTIVE,
                );
            } else if Some(game.ply()) == black_ply {
                draw_rectangle(
                    black_x - 3.0 * scale,
                    y + 1.0,
                    rect.w - (black_x - rect.x) - 2.0,
                    row_h - 2.0,
                    theme::PANEL_ACTIVE,
                );
            }
        }

        let baseline = y + row_h * 0.74;
        let mut number = StackText::new();
        if starts_with_black(game) && row == 0 {
            let _ = write!(number, "1...");
        } else {
            let _ = write!(number, "{}.", row + 1);
        }
        text::draw(number.as_str(), num_x, baseline, 11.0 * scale, theme::MUTED);

        if let Some(ply) = white_ply
            && let Some(san) = game.san(ply)
        {
            let color = game.mover_color(ply).unwrap_or(Color::White);
            draw_san(
                &san.to_string(),
                color,
                white_x,
                baseline,
                text_size,
                sprites,
            );
        }
        if let Some(ply) = black_ply
            && let Some(san) = game.san(ply)
        {
            let color = game.mover_color(ply).unwrap_or(Color::Black);
            draw_san(
                &san.to_string(),
                color,
                black_x,
                baseline,
                text_size,
                sprites,
            );
        }
    }

    if row_count == 0 {
        text::draw(
            "Start position",
            white_x,
            rect.y + header_h + row_h * 0.74,
            text_size,
            theme::MUTED,
        );
    }
}

/// Replaces a leading piece letter in SAN with its small sprite icon.
fn draw_san(san: &str, color: Color, x: f32, baseline: f32, size: f32, sprites: &PieceSprites) {
    let role = match san.as_bytes().first() {
        Some(b'N') => Some(Role::Knight),
        Some(b'B') => Some(Role::Bishop),
        Some(b'R') => Some(Role::Rook),
        Some(b'Q') => Some(Role::Queen),
        Some(b'K') => Some(Role::King),
        _ => None,
    };
    if let Some(role) = role {
        let icon = size * 1.15;
        let center = Vec2::new(x + icon * 0.5, baseline - size * 0.38);
        draw_texture_ex(
            sprites.get(Piece { color, role }),
            center.x - icon * 0.5,
            center.y - icon * 0.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(Vec2::splat(icon)),
                ..Default::default()
            },
        );
        text::draw(
            &san[1..],
            x + icon + 2.0 * scale(),
            baseline,
            size,
            theme::TEXT,
        );
    } else {
        text::draw(san, x, baseline, size, theme::TEXT);
    }
}

/// True when the prompt card has room for its icon, heading, subtitle and
/// puzzle counter without spilling into the navigation bar.
fn prompt_header_fits(card_h: f32, scale: f32) -> bool {
    card_h >= CARD_HINT_MIN_HEIGHT * scale
}

fn draw_prompt(
    rect: Rect,
    game: &Game,
    sprites: &PieceSprites,
    mode: Mode,
    puzzle: Option<PuzzleView>,
    scale: f32,
) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, theme::CARD);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, theme::BORDER);

    if prompt_header_fits(rect.h, scale) {
        let icon = 28.0 * scale;
        let icon_x = rect.x + 12.0 * scale;
        let icon_y = rect.y + 14.0 * scale;
        let king_color = puzzle.map_or(game.turn(), |view| view.solver);
        draw_texture_ex(
            sprites.get(Piece {
                color: king_color,
                role: Role::King,
            }),
            icon_x,
            icon_y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(Vec2::splat(icon)),
                ..Default::default()
            },
        );

        let text_x = icon_x + icon + 10.0 * scale;
        let heading_size = 15.0 * scale;
        let sub_size = 11.5 * scale;
        let heading = if let Some(view) = puzzle {
            match view.status {
                Status::Solved => "Solved",
                Status::Solution => "Solution",
                Status::WrongMove => "Try again",
                Status::YourTurn | Status::AwaitingReply => "Your turn",
            }
        } else if game.is_checkmate() {
            "Checkmate"
        } else if game.is_game_over() {
            "Game over"
        } else {
            "Your turn"
        };
        let heading_color = match puzzle.map(|view| view.message) {
            Some("Try again") => theme::REJECT,
            Some("Checkmate!" | "Correct!") => theme::SUCCESS,
            _ => match puzzle.map(|view| view.status) {
                Some(Status::Solved) => theme::SUCCESS,
                _ => theme::TEXT,
            },
        };
        text::draw(
            heading,
            text_x,
            rect.y + 25.0 * scale,
            heading_size,
            heading_color,
        );

        let subtitle = match puzzle {
            Some(view) if !view.message.is_empty() => view.message.to_string(),
            Some(view) => match view.status {
                Status::Solved => "All moves found.".to_string(),
                Status::Solution => "Solution shown.".to_string(),
                Status::WrongMove => "Try again".to_string(),
                Status::YourTurn | Status::AwaitingReply => {
                    let side = if view.solver == Color::White {
                        "white"
                    } else {
                        "black"
                    };
                    format!("Find the best move for {side}")
                }
            },
            None => match game.turn() {
                Color::White => "Find the best move for white".to_string(),
                Color::Black => "Find the best move for black".to_string(),
            },
        };
        text::draw(
            &subtitle,
            text_x,
            rect.y + 42.0 * scale,
            sub_size,
            theme::MUTED,
        );

        if let Some(view) = puzzle {
            let counter = format!("Puzzle {} / {}", view.index + 1, view.count);
            let counter_size = 10.5 * scale;
            let counter_width = text::measure(&counter, counter_size);
            text::draw(
                &counter,
                rect.x + rect.w - counter_width - 10.0 * scale,
                rect.y + 24.0 * scale,
                counter_size,
                theme::MUTED,
            );
        }
    }

    if let Some(view) = puzzle {
        if rect.h >= PUZZLE_BUTTONS_MIN_HEIGHT * scale {
            draw_puzzle_buttons(rect, scale, view);
        }
    } else if rect.h >= CARD_NAV_HINT_MIN_HEIGHT * scale {
        let hint = if mode == Mode::Analysis {
            "Left/Right or ,/. step  -  Home/End jump"
        } else {
            ",/. step  -  Home/End jump"
        };
        text::draw(
            hint,
            rect.x + 12.0 * scale,
            rect.y + rect.h - 14.0 * scale,
            10.5 * scale,
            theme::MUTED,
        );
    }
}

fn puzzle_button_rects(rect: Rect, scale: f32) -> [Rect; 3] {
    let pad = 10.0 * scale;
    let gap = 6.0 * scale;
    let y = rect.y + rect.h - 42.0 * scale;
    let h = 30.0 * scale;
    let widths: [f32; 3] = std::array::from_fn(|index| {
        (text::measure(PUZZLE_BUTTONS[index], 10.5 * scale) + 14.0 * scale)
            .min((rect.w - 2.0 * pad - 2.0 * gap) * 0.4)
    });
    let total: f32 = widths.iter().sum::<f32>() + 2.0 * gap;
    let extra = ((rect.w - 2.0 * pad - total) / 3.0).max(0.0);
    let mut x = rect.x + pad;
    std::array::from_fn(|index| {
        let w = widths[index] + extra;
        let button = Rect::new(x, y, w, h);
        x += w + gap;
        button
    })
}

fn puzzle_buttons_enabled(view: PuzzleView) -> [bool; 3] {
    [
        view.status == Status::YourTurn,
        view.status != Status::Solution,
        true,
    ]
}

fn draw_puzzle_buttons(rect: Rect, scale: f32, view: PuzzleView) {
    let enabled = puzzle_buttons_enabled(view);
    for (index, (button, label)) in puzzle_button_rects(rect, scale)
        .into_iter()
        .zip(PUZZLE_BUTTONS)
        .enumerate()
    {
        let active = enabled[index];
        let highlighted = index == 0 && view.hint_active;
        draw_rectangle(
            button.x,
            button.y,
            button.w,
            button.h,
            if highlighted {
                theme::PANEL_ACTIVE
            } else if active {
                theme::PANEL_ALT
            } else {
                theme::PANEL
            },
        );
        draw_rectangle_lines(button.x, button.y, button.w, button.h, 1.0, theme::BORDER);
        let size = 10.5 * scale;
        let width = text::measure(label, size);
        text::draw(
            label,
            button.x + (button.w - width) * 0.5,
            button.y + button.h * 0.66,
            size,
            if active { theme::TEXT } else { theme::MUTED },
        );
    }
}

fn nav_button_rects(rect: Rect, scale: f32) -> [Rect; 5] {
    let pad = 6.0 * scale;
    let gap = 5.0 * scale;
    let w = (rect.w - 2.0 * pad - 4.0 * gap) / 5.0;
    let h = rect.h - 10.0 * scale;
    let y = rect.y + 5.0 * scale;
    std::array::from_fn(|index| Rect::new(rect.x + pad + index as f32 * (w + gap), y, w, h))
}

fn nav_buttons_enabled(puzzle: Option<PuzzleView>) -> [bool; 5] {
    let history = puzzle.is_none_or(PuzzleView::nav_enabled);
    [history, history, history, history, true]
}

fn draw_nav(rect: Rect, puzzle: Option<PuzzleView>, scale: f32) {
    let enabled = nav_buttons_enabled(puzzle);
    for (index, (button, label)) in nav_button_rects(rect, scale)
        .into_iter()
        .zip(NAV_BUTTONS)
        .enumerate()
    {
        let active = enabled[index];
        draw_rectangle(
            button.x,
            button.y,
            button.w,
            button.h,
            if active {
                theme::PANEL_ALT
            } else {
                theme::PANEL
            },
        );
        draw_rectangle_lines(button.x, button.y, button.w, button.h, 1.0, theme::BORDER);
        let size = 12.0 * scale;
        let width = text::measure(label, size);
        text::draw(
            label,
            button.x + (button.w - width) * 0.5,
            button.y + button.h * 0.66,
            size,
            if active { theme::TEXT } else { theme::MUTED },
        );
    }
}

fn menu_rect(panel: Rect, scale: f32) -> Rect {
    let w = panel.w * 0.7;
    let h = 4.0 * 34.0 * scale + 12.0 * scale;
    Rect::new(
        panel.x + (panel.w - w) * 0.5,
        panel.y + panel.h - h - NAV_HEIGHT * scale - 8.0 * scale,
        w,
        h,
    )
}

fn menu_button_rects(panel: Rect, scale: f32) -> [Rect; 4] {
    let menu = menu_rect(panel, scale);
    let row_h = 34.0 * scale;
    let pad = 6.0 * scale;
    std::array::from_fn(|index| {
        Rect::new(
            menu.x + pad,
            menu.y + pad + index as f32 * row_h,
            menu.w - 2.0 * pad,
            row_h - 2.0 * scale,
        )
    })
}

fn draw_menu_at(rect: Rect, buttons: [Rect; 4], mode: Mode, scale: f32) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, theme::CARD);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, theme::FOCUS);
    let size = 13.0 * scale;
    for (button, choice) in buttons.into_iter().zip(ALL_MODES) {
        let active = choice == mode;
        if active {
            draw_rectangle(button.x, button.y, button.w, button.h, theme::PANEL_ACTIVE);
        }
        text::draw(
            choice.name(),
            button.x + 12.0 * scale,
            button.y + button.h * 0.68,
            size,
            if active { theme::TEXT } else { theme::MUTED },
        );
    }
}

fn draw_menu(panel: Rect, mode: Mode, scale: f32) {
    draw_menu_at(
        menu_rect(panel, scale),
        menu_button_rects(panel, scale),
        mode,
        scale,
    );
}

/// Bottom-right mode menu button used in Editor, where the board is full width.
fn editor_menu_button_rect(scale: f32, screen_width: f32, screen_height: f32) -> Rect {
    Rect::new(
        screen_width - 72.0 * scale,
        screen_height - 42.0 * scale,
        56.0 * scale,
        28.0 * scale,
    )
}

fn editor_menu_rect(scale: f32, button: Rect) -> Rect {
    let h = 4.0 * 34.0 * scale + 12.0 * scale;
    Rect::new(
        button.x + button.w - 144.0 * scale,
        button.y - h - 8.0 * scale,
        144.0 * scale,
        h,
    )
}

fn editor_menu_button_rects(menu: Rect, scale: f32) -> [Rect; 4] {
    let row_h = 34.0 * scale;
    let pad = 6.0 * scale;
    std::array::from_fn(|index| {
        Rect::new(
            menu.x + pad,
            menu.y + pad + index as f32 * row_h,
            menu.w - 2.0 * pad,
            row_h - 2.0 * scale,
        )
    })
}

/// Draws the Editor's Menu button and, when open, its mode selection overlay.
pub fn draw_editor_controls(mode: Mode, menu_open: bool) {
    let scale = scale();
    let button = editor_menu_button_rect(scale, screen_width(), screen_height());
    draw_rectangle(button.x, button.y, button.w, button.h, theme::PANEL_ALT);
    draw_rectangle_lines(button.x, button.y, button.w, button.h, 1.0, theme::BORDER);
    let label = "Menu";
    let size = 12.0 * scale;
    let width = text::measure(label, size);
    text::draw(
        label,
        button.x + (button.w - width) * 0.5,
        button.y + button.h * 0.66,
        size,
        theme::TEXT,
    );
    if menu_open {
        let menu = editor_menu_rect(scale, button);
        draw_menu_at(menu, editor_menu_button_rects(menu, scale), mode, scale);
    }
}

/// Resolves clicks on the Editor's Menu button and its mode overlay.
fn editor_menu_action(
    point: Vec2,
    menu_open: bool,
    scale: f32,
    screen_width: f32,
    screen_height: f32,
) -> Option<PanelAction> {
    let button = editor_menu_button_rect(scale, screen_width, screen_height);
    if button.contains(point) {
        return Some(PanelAction::Menu);
    }
    if !menu_open {
        return None;
    }
    let menu = editor_menu_rect(scale, button);
    // Consume every click while the menu is open, including its padding, so
    // it never falls through to the board editor.
    Some(
        editor_menu_button_rects(menu, scale)
            .into_iter()
            .zip(ALL_MODES)
            .find(|(rect, _)| rect.contains(point))
            .map(|(_, choice)| PanelAction::SelectMode(choice))
            .unwrap_or(PanelAction::Menu),
    )
}

/// Reads a left click on the panel and returns the action it represents.
/// Resolves clicks while the non-Editor mode menu is open.
fn panel_menu_action(point: Vec2, panel: Rect, scale: f32) -> Option<PanelAction> {
    let menu = menu_rect(panel, scale);
    if let Some((_, choice)) = menu_button_rects(panel, scale)
        .into_iter()
        .zip(ALL_MODES)
        .find(|(rect, _)| rect.contains(point))
    {
        return Some(PanelAction::SelectMode(choice));
    }
    if nav_button_rects(nav_rect_for(panel, scale), scale)[4].contains(point) {
        return Some(PanelAction::Menu);
    }
    (!panel.contains(point) && !menu.contains(point)).then_some(PanelAction::Menu)
}

pub fn handle_click(
    game: &Game,
    layout: &BoardLayout,
    mode: Mode,
    puzzle: Option<PuzzleView>,
    menu_open: bool,
) -> Option<PanelAction> {
    if !is_mouse_button_pressed(MouseButton::Left) {
        return None;
    }
    let point: Vec2 = mouse_position().into();
    let panel = layout.panel_rect();
    let scale = scale();

    if mode == Mode::Editor {
        return editor_menu_action(point, menu_open, scale, screen_width(), screen_height());
    }

    if menu_open {
        return panel_menu_action(point, panel, scale);
    }

    let list = list_rect(layout);
    let header_h = HEADER_HEIGHT * scale;
    if list.h > header_h && list.contains(point) && point.y >= list.y + header_h {
        if mode == Mode::Puzzle && !puzzle.is_some_and(PuzzleView::nav_enabled) {
            return None;
        }
        let (skipped, row_count) = scroll_window(game, list, scale);
        let row = skipped + ((point.y - list.y - header_h) / row_height(scale)) as usize;
        if row < row_count {
            let (_, _, black_x) = columns(list, scale);
            let (white_ply, black_ply) = row_plies(game, row);
            let ply = if point.x >= black_x {
                black_ply
            } else {
                white_ply
            };
            if let Some(ply) = ply {
                return Some(PanelAction::Jump(ply));
            }
        }
        return None;
    }

    let card = card_rect(layout);
    if card.h >= PUZZLE_BUTTONS_MIN_HEIGHT * scale && card.contains(point) {
        let view = puzzle.filter(|_| mode == Mode::Puzzle)?;
        let enabled = puzzle_buttons_enabled(view);
        return puzzle_button_rects(card, scale)
            .into_iter()
            .zip([
                PanelAction::Hint,
                PanelAction::Solution,
                PanelAction::NextPuzzle,
            ])
            .enumerate()
            .find(|(index, (rect, _))| enabled[*index] && rect.contains(point))
            .map(|(_, (_, action))| action);
    }

    let nav = nav_rect(layout);
    if nav.contains(point) {
        let enabled = nav_buttons_enabled(puzzle);
        return nav_button_rects(nav, scale)
            .into_iter()
            .zip([
                PanelAction::First,
                PanelAction::Prev,
                PanelAction::Next,
                PanelAction::Last,
                PanelAction::Menu,
            ])
            .enumerate()
            .find(|(index, (rect, _))| enabled[*index] && rect.contains(point))
            .map(|(_, (_, action))| action);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::a11y;

    #[test]
    fn mode_decoding_matches_accessibility_codes() {
        assert_eq!(Mode::from_code(a11y::MODE_PLAY), Mode::Play);
        assert_eq!(Mode::from_code(a11y::MODE_ANALYSIS), Mode::Analysis);
        assert_eq!(Mode::from_code(a11y::MODE_EDITOR), Mode::Editor);
        assert_eq!(Mode::from_code(a11y::MODE_PUZZLE), Mode::Puzzle);
        for mode in ALL_MODES {
            assert_eq!(Mode::from_code(mode.code()), mode);
        }
    }

    #[test]
    fn move_rows_follow_the_initial_mover() {
        let mut black_first = Game::from_fen("7k/6pp/p7/8/8/8/5PPP/3R2K1 b - - 0 1").unwrap();
        black_first.try_play_uci("a6a5").unwrap();
        black_first.try_play_uci("d1d8").unwrap();
        assert_eq!(move_row_count(&black_first), 2);
        assert_eq!(row_plies(&black_first, 0), (None, Some(1)));
        assert_eq!(row_plies(&black_first, 1), (Some(2), None));

        let mut white_first = Game::new();
        white_first.try_play_uci("e2e4").unwrap();
        white_first.try_play_uci("e7e5").unwrap();
        assert_eq!(move_row_count(&white_first), 1);
        assert_eq!(row_plies(&white_first, 0), (Some(1), Some(2)));
    }

    #[test]
    fn panel_regions_never_overlap_when_compact() {
        for panel_h in [60.0, 102.4, 186.0, 400.0] {
            for scale in [0.8, 1.0, 1.5] {
                let panel = Rect::new(100.0, 50.0, 240.0, panel_h);
                let list = list_rect_for(panel, scale);
                let card = card_rect_for(panel, scale);
                let nav = nav_rect_for(panel, scale);
                assert!(
                    list.y + list.h <= card.y + 0.01,
                    "h={panel_h} scale={scale}"
                );
                assert!(card.y + card.h <= nav.y + 0.01, "h={panel_h} scale={scale}");
                assert!(
                    nav.y + nav.h <= panel.y + panel.h + 0.01,
                    "h={panel_h} scale={scale}"
                );
            }
        }
    }

    #[test]
    fn short_panels_show_no_move_rows_or_prompt_content() {
        let scale = 0.8;
        let panel = Rect::new(100.0, 50.0, 240.0, 60.0);
        let card = card_rect_for(panel, 1.0);
        assert!(!prompt_header_fits(card.h, 1.0));

        let mut game = Game::new();
        game.try_play_uci("e2e4").unwrap();
        let list = Rect::new(panel.x, panel.y, panel.w, 28.6);
        let (skipped, row_count) = scroll_window(&game, list, scale);
        assert_eq!(skipped, row_count);
        assert_eq!(row_count, 1);
    }

    #[test]
    fn editor_menu_button_toggles_in_both_states() {
        let scale = 0.9;
        let (width, height) = (900.0, 760.0);
        let button = editor_menu_button_rect(scale, width, height);
        let center = Vec2::new(button.x + button.w * 0.5, button.y + button.h * 0.5);
        assert_eq!(
            editor_menu_action(center, false, scale, width, height),
            Some(PanelAction::Menu)
        );
        assert_eq!(
            editor_menu_action(center, true, scale, width, height),
            Some(PanelAction::Menu)
        );
        let outside = Vec2::new(10.0, 10.0);
        assert_eq!(
            editor_menu_action(outside, false, scale, width, height),
            None
        );
        assert_eq!(
            editor_menu_action(outside, true, scale, width, height),
            Some(PanelAction::Menu)
        );
        let menu = editor_menu_rect(scale, button);
        let row = editor_menu_button_rects(menu, scale)[0];
        let row_center = Vec2::new(row.x + row.w * 0.5, row.y + row.h * 0.5);
        assert_eq!(
            editor_menu_action(row_center, true, scale, width, height),
            Some(PanelAction::SelectMode(Mode::Play))
        );
        let padding = Vec2::new(menu.x + menu.w * 0.5, menu.y + 2.0 * scale);
        assert_eq!(
            editor_menu_action(padding, true, scale, width, height),
            Some(PanelAction::Menu)
        );
    }

    #[test]
    fn panel_menu_button_closes_the_open_menu() {
        let scale = 0.9;
        let panel = Rect::new(100.0, 50.0, 240.0, 400.0);
        let nav = nav_rect_for(panel, scale);
        let menu_button = nav_button_rects(nav, scale)[4];
        let center = Vec2::new(
            menu_button.x + menu_button.w * 0.5,
            menu_button.y + menu_button.h * 0.5,
        );
        assert_eq!(
            panel_menu_action(center, panel, scale),
            Some(PanelAction::Menu)
        );
        let row = menu_button_rects(panel, scale)[3];
        let row_center = Vec2::new(row.x + row.w * 0.5, row.y + row.h * 0.5);
        assert_eq!(
            panel_menu_action(row_center, panel, scale),
            Some(PanelAction::SelectMode(Mode::Editor))
        );
        let outside = Vec2::new(10.0, 10.0);
        assert_eq!(
            panel_menu_action(outside, panel, scale),
            Some(PanelAction::Menu)
        );
    }

    #[test]
    fn compact_menu_buttons_stay_inside_the_menu_bounds() {
        for panel_h in [102.4, 186.0, 400.0] {
            let panel = Rect::new(100.0, 50.0, 240.0, panel_h);
            let menu = menu_rect(panel, 0.8);
            for button in menu_button_rects(panel, 0.8) {
                assert!(menu.contains(Vec2::new(
                    button.x + button.w * 0.5,
                    button.y + button.h * 0.5
                )));
            }
        }
    }
}
