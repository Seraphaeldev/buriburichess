//! Simple board editor: place/remove pieces and set side to move.

use macroquad::input::{MouseButton, is_mouse_button_pressed, mouse_position};
use macroquad::math::{Rect, Vec2};
use macroquad::shapes::{draw_rectangle, draw_rectangle_lines};
use macroquad::text::{draw_text, measure_text};
use shakmaty::{Board, Color, Piece, Role, Square};

use crate::ui::board::BoardLayout;
use crate::ui::pieces::PieceSprites;
use crate::ui::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Piece(Piece),
    Erase,
}

pub struct EditorState {
    board: Board,
    turn: Color,
    tool: Tool,
    pub message: Option<String>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorState {
    pub fn new() -> Self {
        Self {
            board: Board::default(),
            turn: Color::White,
            tool: Tool::Piece(Piece {
                color: Color::White,
                role: Role::Pawn,
            }),
            message: None,
        }
    }

    pub fn from_game(board: Board, turn: Color) -> Self {
        Self {
            board,
            turn,
            tool: Tool::Piece(Piece {
                color: Color::White,
                role: Role::Pawn,
            }),
            message: None,
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn turn(&self) -> Color {
        self.turn
    }

    pub fn toggle_turn(&mut self) {
        self.turn = !self.turn;
    }

    pub fn clear(&mut self) {
        self.board = Board::empty();
        self.message = None;
    }

    pub fn reset_start(&mut self) {
        self.board = Board::default();
        self.turn = Color::White;
        self.message = None;
    }

    pub fn apply_at(&mut self, square: Square) {
        match self.tool {
            Tool::Erase => {
                self.board.discard_piece_at(square);
            }
            Tool::Piece(piece) => {
                self.board.set_piece_at(square, piece);
            }
        }
        self.message = None;
    }

    pub fn palette_hit(&self, point: Vec2, layout: &BoardLayout) -> Option<Tool> {
        for (rect, tool) in self.palette_items(layout) {
            if rect.contains(point) {
                return Some(tool);
            }
        }
        None
    }

    pub fn handle_click(&mut self, layout: &BoardLayout) -> bool {
        if !is_mouse_button_pressed(MouseButton::Left) {
            return false;
        }
        let point: Vec2 = mouse_position().into();
        if let Some(tool) = self.palette_hit(point, layout) {
            self.tool = tool;
            return true;
        }
        if let Some(square) = layout.square_at(point) {
            self.apply_at(square);
            return true;
        }
        false
    }

    pub fn draw(&self, sprites: &PieceSprites, layout: &BoardLayout) {
        let scale = theme::text_scale();
        let y = layout.origin().y + layout.square() * 8.0 + 22.0 * scale;
        let title = "Editor: click a piece, then a square. C clear, S start, T side to move.";
        draw_text(title, layout.origin().x, y, 14.0 * scale, theme::MUTED);

        for (rect, tool) in self.palette_items(layout) {
            let selected = self.tool == tool;
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                if selected {
                    theme::SELECTED
                } else {
                    theme::GAME_BG
                },
            );
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                if selected { 2.0 } else { 1.0 },
                if selected { theme::FOCUS } else { theme::MUTED },
            );
            match tool {
                Tool::Erase => {
                    let label = "X";
                    let size = 18.0 * scale;
                    let width = measure_text(label, None, size as u16, 1.0).width;
                    draw_text(
                        label,
                        rect.x + (rect.w - width) * 0.5,
                        rect.y + rect.h * 0.65,
                        size,
                        theme::REJECT,
                    );
                }
                Tool::Piece(piece) => {
                    let center = Vec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
                    let size = rect.w * 0.82;
                    draw_texture_centered(sprites, piece, center, size);
                }
            }
        }

        let turn = match self.turn {
            Color::White => "White to move",
            Color::Black => "Black to move",
        };
        draw_text(
            turn,
            layout.origin().x,
            y + layout.square() + 28.0 * scale,
            14.0 * scale,
            theme::TEXT,
        );

        if let Some(message) = &self.message {
            draw_text(
                message,
                layout.origin().x,
                y + layout.square() + 46.0 * scale,
                14.0 * scale,
                theme::REJECT,
            );
        }
    }

    fn palette_items(&self, layout: &BoardLayout) -> Vec<(Rect, Tool)> {
        let scale = theme::text_scale();
        let size = (layout.square() * 0.62).clamp(28.0, 44.0 * scale);
        let gap = 6.0 * scale;
        let x0 = layout.origin().x;
        let y0 = layout.origin().y + layout.square() * 8.0 + 34.0 * scale;
        let roles = [
            Role::King,
            Role::Queen,
            Role::Rook,
            Role::Bishop,
            Role::Knight,
            Role::Pawn,
        ];
        let mut items = Vec::new();
        for (i, role) in roles.iter().enumerate() {
            let x = x0 + i as f32 * (size + gap);
            items.push((
                Rect::new(x, y0, size, size),
                Tool::Piece(Piece {
                    color: Color::White,
                    role: *role,
                }),
            ));
        }
        for (i, role) in roles.iter().enumerate() {
            let x = x0 + i as f32 * (size + gap);
            items.push((
                Rect::new(x, y0 + size + gap, size, size),
                Tool::Piece(Piece {
                    color: Color::Black,
                    role: *role,
                }),
            ));
        }
        let erase_x = x0 + 6.0 * (size + gap);
        items.push((Rect::new(erase_x, y0, size, size), Tool::Erase));
        items
    }
}

fn draw_texture_centered(sprites: &PieceSprites, piece: Piece, center: Vec2, size: f32) {
    use macroquad::color::WHITE;
    use macroquad::texture::{DrawTextureParams, draw_texture_ex};
    draw_texture_ex(
        sprites.get(piece),
        center.x - size * 0.5,
        center.y - size * 0.5,
        WHITE,
        DrawTextureParams {
            dest_size: Some(Vec2::splat(size)),
            ..Default::default()
        },
    );
}
