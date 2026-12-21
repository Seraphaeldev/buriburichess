//! Board rendering. Pieces come from individually authored PNG sprites that
//! are decoded once at startup; the board itself is drawn with vector shapes.

use macroquad::color::{Color, WHITE};
use macroquad::math::{Rect, Vec2};
use macroquad::shapes::{draw_circle, draw_rectangle, draw_rectangle_lines};
use macroquad::text::{draw_text, measure_text};
use macroquad::texture::{DrawTextureParams, draw_texture_ex};
use shakmaty::{Color as PieceColor, File, Piece, Rank, Role, Square};

use crate::anim::Animations;
use crate::game::Game;
use crate::ui::pieces::PieceSprites;
use crate::ui::theme;

const BOARD_MARGIN: f32 = 40.0;
const BOARD_TOP_SPACE: f32 = 56.0;
const BOARD_BOTTOM_SPACE: f32 = 56.0;
const FILE_LABELS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
const RANK_LABELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];
const REJECT_DURATION: f64 = 0.4;

/// Promotion choices in the order they are offered and keyed 1 through 4.
pub const PROMOTION_ROLES: [Role; 4] = [Role::Queen, Role::Rook, Role::Bishop, Role::Knight];

/// Everything the board draws on top of the position.
#[derive(Clone, Copy, Default)]
pub struct ViewState {
    pub selected: Option<Square>,
    pub hovered: Option<Square>,
    /// Only set after keyboard navigation, so a mouse user sees no extra ring.
    pub focus: Option<Square>,
    /// Landing square and colour while a promotion choice is open.
    pub promotion: Option<(Square, PieceColor)>,
    /// Illegal destination and the time it was rejected.
    pub rejected: Option<(Square, f64)>,
}

/// Maps screen coordinates to board squares and back.
#[derive(Clone, Copy)]
pub struct BoardLayout {
    origin: Vec2,
    square: f32,
    /// 0 shows White's side, 1 shows Black's side; values between are a turn.
    flip: f32,
}

impl BoardLayout {
    /// Computes a centered board with an explicit orientation.
    pub fn new_oriented(screen_width: f32, screen_height: f32, flipped: bool) -> Self {
        let available_width = (screen_width - 2.0 * BOARD_MARGIN).max(8.0);
        let available_height = (screen_height - BOARD_TOP_SPACE - BOARD_BOTTOM_SPACE).max(8.0);
        let square = available_width.min(available_height) / 8.0;
        let board_size = square * 8.0;
        let origin = Vec2::new(
            (screen_width - board_size) * 0.5,
            BOARD_TOP_SPACE + (available_height - board_size) * 0.5,
        );
        Self {
            origin,
            square,
            flip: if flipped { 1.0 } else { 0.0 },
        }
    }

    /// Returns whether the board is shown from Black's side.
    pub fn flipped(&self) -> bool {
        self.flip >= 0.5
    }

    /// Returns a copy with an in-flight turn progress value.
    pub fn with_flip(&self, flip: f32) -> Self {
        Self {
            flip: flip.clamp(0.0, 1.0),
            ..*self
        }
    }

    /// Returns a copy shifted by `offset` (used for screen shake).
    pub fn shifted(&self, offset: Vec2) -> Self {
        Self {
            origin: self.origin + offset,
            ..*self
        }
    }

    /// Horizontal and vertical compression of the board mid-turn.
    fn turn_scale(&self) -> f32 {
        (std::f32::consts::PI * self.flip).cos().abs()
    }

    /// Small lift that makes the compressed board feel like it is turning.
    fn turn_lift(&self) -> f32 {
        -12.0 * (std::f32::consts::PI * self.flip).sin()
    }

    /// Applies the turn transform around the board's center.
    fn transform(&self, point: Vec2) -> Vec2 {
        let center = Vec2::new(
            self.origin.x + 4.0 * self.square,
            self.origin.y + 4.0 * self.square,
        );
        center + (point - center) * self.turn_scale() + Vec2::new(0.0, self.turn_lift())
    }

    /// Returns the square under `point`, if the point is on the board.
    pub fn square_at(&self, point: Vec2) -> Option<Square> {
        let file = (point.x - self.origin.x) / self.square;
        let rank = (self.origin.y + self.square * 8.0 - point.y) / self.square;
        if (0.0..8.0).contains(&file) && (0.0..8.0).contains(&rank) {
            let mut file = file as u32;
            let mut rank = rank as u32;
            if self.flipped() {
                file = 7 - file;
                rank = 7 - rank;
            }
            Some(Square::from_coords(File::new(file), Rank::new(rank)))
        } else {
            None
        }
    }

    /// Returns the screen-space center of `square`, including turn animation.
    pub fn center(&self, square: Square) -> Vec2 {
        let mut file = square.file().to_u32() as f32;
        let mut rank = square.rank().to_u32() as f32;
        if self.flipped() {
            file = 7.0 - file;
            rank = 7.0 - rank;
        }
        self.transform(Vec2::new(
            self.origin.x + (file + 0.5) * self.square,
            self.origin.y + (7.0 - rank + 0.5) * self.square,
        ))
    }

    /// Hit area for promotion choice `index`, in the margin above or below
    /// the board so it never leaves the window on the first or last rank.
    pub fn promotion_choice(&self, to: Square, index: usize, scale: f32) -> Rect {
        let size = (self.square * 0.5).min(44.0 * scale).max(24.0);
        let gap = size * 0.25;
        let total = size * 4.0 + gap * 3.0;
        let x = self.origin.x + (self.square * 8.0 - total) * 0.5 + index as f32 * (size + gap);
        let y = if to.rank() >= Rank::Sixth {
            self.origin.y - size - 6.0
        } else {
            self.origin.y + self.square * 8.0 + 6.0
        };
        Rect::new(x, y, size, size)
    }

    /// Draws the board, highlights, coordinates and all pieces.
    ///
    /// `hidden` is the square of a piece currently being dragged.
    pub fn draw(
        &self,
        game: &Game,
        sprites: &PieceSprites,
        view: ViewState,
        hidden: Option<Square>,
        animations: &Animations,
        now: f64,
    ) {
        let scale = theme::text_scale();
        self.draw_squares();
        if let Some(move_) = game.last_move() {
            self.draw_highlight(move_.from().unwrap_or(move_.to()), theme::SELECTION);
            // After a move the side to move has flipped, so `!turn()` is the
            // color that made the last move.
            let landing = match move_.castling_side() {
                Some(side) => side.king_to(!game.turn()),
                None => move_.to(),
            };
            self.draw_highlight(landing, theme::SELECTION);
        }
        if let Some(square) = view.selected {
            self.draw_highlight(square, theme::SELECTED);
            if view.promotion.is_none() {
                self.draw_legal_moves(game, square);
            }
        }
        if let Some(square) = view
            .hovered
            .filter(|hovered| Some(*hovered) != view.selected)
        {
            self.draw_highlight(square, theme::HOVER);
        }
        if let Some(square) = view.focus {
            let turn_scale = self.turn_scale();
            let center = self.center(square);
            draw_rectangle_lines(
                center.x - self.square * turn_scale * 0.5,
                center.y - self.square * turn_scale * 0.5,
                self.square * turn_scale,
                self.square * turn_scale,
                3.0 * scale * turn_scale,
                theme::FOCUS,
            );
        }
        self.draw_coordinates();

        for rank in (0..8).rev() {
            for file in 0..8 {
                let square = Square::from_coords(File::new(file), Rank::new(rank));
                if Some(square) == hidden || animations.covers(square) {
                    continue;
                }
                if let Some(piece) = game.piece_at(square) {
                    self.draw_sprite(sprites, self.center(square), piece, 1.0, 1.0);
                }
            }
        }

        for animation in animations.moves() {
            if let Some((piece, center, alpha)) = animation.captured_frame(now) {
                self.draw_sprite(sprites, center, piece, alpha, 0.4 + 0.6 * alpha);
            }
            self.draw_sprite(
                sprites,
                animation.position(now),
                animation.piece(),
                1.0,
                1.0,
            );
        }

        if let Some(pulse) = animations.check_pulse(now)
            && let Some(king) = game.board().king_of(game.turn())
        {
            let turn_scale = self.turn_scale();
            let center = self.center(king);
            let rect = Rect::new(
                center.x - self.square * turn_scale * 0.5,
                center.y - self.square * turn_scale * 0.5,
                self.square * turn_scale,
                self.square * turn_scale,
            );
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                Color {
                    a: 45.0 + 85.0 * pulse,
                    ..theme::CHECK
                },
            );
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                3.0 * scale * turn_scale,
                Color {
                    a: 120.0 + 135.0 * pulse,
                    ..theme::CHECK
                },
            );
        }

        self.draw_rejection(view.rejected, now, scale);
        if let Some((square, color)) = view.promotion {
            self.draw_promotion(sprites, square, color, scale);
        }
    }

    /// Draws a piece sprite at an arbitrary screen position (used while dragging).
    pub fn draw_piece_at(&self, sprites: &PieceSprites, center: Vec2, piece: Piece) {
        self.draw_sprite(sprites, center, piece, 1.0, 1.0);
    }

    fn draw_squares(&self) {
        let scale = self.turn_scale();
        let draw = |file: u32, rank: u32, color| {
            let (screen_file, screen_rank) = if self.flipped() {
                (7 - file, 7 - rank)
            } else {
                (file, rank)
            };
            let center = self.transform(Vec2::new(
                self.origin.x + (screen_file as f32 + 0.5) * self.square,
                self.origin.y + (7 - screen_rank) as f32 * self.square + self.square * 0.5,
            ));
            draw_rectangle(
                center.x - self.square * scale * 0.5,
                center.y - self.square * scale * 0.5,
                self.square * scale,
                self.square * scale,
                color,
            );
        };
        for rank in 0..8 {
            for file in 0..8 {
                let color = if (file + rank) % 2 == 0 {
                    theme::BOARD_LIGHT
                } else {
                    theme::BOARD_DARK
                };
                draw(file, rank, color);
            }
        }
    }

    fn draw_coordinates(&self) {
        // Coordinates live in the navy margin, where MUTED has 9.7:1 contrast
        // instead of the 1.3:1 it has on a light square.
        let scale = self.turn_scale();
        if scale < 0.12 {
            return;
        }
        let base_size = (self.square * 0.22).min(self.origin.x - 10.0).max(9.0);
        let font_size = base_size * scale;
        for index in 0..8 {
            let file_label = FILE_LABELS[index as usize];
            let file_width = measure_text(file_label, None, font_size as u16, 1.0).width;
            let file_at = self.transform(Vec2::new(
                self.origin.x + (index as f32 + 0.5) * self.square - file_width * 0.5,
                self.origin.y + 8.0 * self.square + font_size + 6.0,
            ));
            draw_text(file_label, file_at.x, file_at.y, font_size, theme::MUTED);
            let rank_label = RANK_LABELS[index as usize];
            let rank_at = self.transform(Vec2::new(
                self.origin.x - font_size - 8.0,
                self.origin.y + (7.0 - index as f32 + 0.5) * self.square + font_size * 0.35,
            ));
            draw_text(rank_label, rank_at.x, rank_at.y, font_size, theme::MUTED);
        }
    }

    fn draw_highlight(&self, square: Square, color: Color) {
        let scale = self.turn_scale();
        let center = self.center(square);
        draw_rectangle(
            center.x - self.square * scale * 0.5,
            center.y - self.square * scale * 0.5,
            self.square * scale,
            self.square * scale,
            color,
        );
    }

    fn draw_legal_moves(&self, game: &Game, from: Square) {
        let scale = self.turn_scale();
        for target in game.legal_targets(from) {
            let center = self.center(target);
            draw_circle(center.x, center.y, self.square * 0.12 * scale, theme::LEGAL);
        }
    }

    fn draw_rejection(&self, rejected: Option<(Square, f64)>, now: f64, scale: f32) {
        let Some((square, born)) = rejected else {
            return;
        };
        let elapsed = now - born;
        if !(0.0..REJECT_DURATION).contains(&elapsed) {
            return;
        }
        let turn_scale = self.turn_scale();
        let center = self.center(square);
        let alpha = ((1.0 - elapsed / REJECT_DURATION) * 255.0) as f32;
        draw_rectangle_lines(
            center.x - self.square * turn_scale * 0.5,
            center.y - self.square * turn_scale * 0.5,
            self.square * turn_scale,
            self.square * turn_scale,
            3.0 * scale * turn_scale,
            Color {
                a: alpha,
                ..theme::REJECT
            },
        );
    }

    fn draw_promotion(&self, sprites: &PieceSprites, to: Square, color: PieceColor, scale: f32) {
        let turn_scale = self.turn_scale();
        if turn_scale < 0.12 {
            return;
        }
        for (index, role) in PROMOTION_ROLES.iter().enumerate() {
            let rect = self.promotion_choice(to, index, scale);
            let center = self.transform(Vec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5));
            let width = (rect.w + 10.0) * turn_scale;
            let height = (rect.h + 10.0) * turn_scale;
            draw_rectangle(
                center.x - width * 0.5,
                center.y - height * 0.5,
                width,
                height,
                theme::NAVY,
            );
            draw_rectangle_lines(
                center.x - width * 0.5,
                center.y - height * 0.5,
                width,
                height,
                2.0 * turn_scale,
                theme::FOCUS,
            );
            let sprite_center =
                self.transform(Vec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.45));
            self.draw_sprite(
                sprites,
                sprite_center,
                Piece { color, role: *role },
                1.0,
                0.7,
            );
            let key = (index + 1).to_string();
            let key_size = (11.0 * scale).max(9.0) * turn_scale;
            let key_width = measure_text(&key, None, key_size as u16, 1.0).width;
            let key_at = self.transform(Vec2::new(
                rect.x + rect.w - key_width / turn_scale - 2.0,
                rect.y + rect.h - 2.0,
            ));
            draw_text(&key, key_at.x, key_at.y, key_size, theme::TEXT);
        }
    }

    fn draw_sprite(
        &self,
        sprites: &PieceSprites,
        center: Vec2,
        piece: Piece,
        alpha: f32,
        scale: f32,
    ) {
        let size = self.square * scale * self.turn_scale();
        let tint = Color { a: alpha, ..WHITE };
        draw_texture_ex(
            sprites.get(piece),
            center.x - size * 0.5,
            center.y - size * 0.5,
            tint,
            DrawTextureParams {
                dest_size: Some(Vec2::splat(size)),
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotion_choices_stay_inside_the_window() {
        for (width, height) in [(900.0, 760.0), (480.0, 400.0), (1600.0, 900.0)] {
            let layout = BoardLayout::new_oriented(width, height, false);
            // A promoting pawn lands on the first or last rank; both pickers
            // must sit in the navy margin, not hang off the window edge.
            for to in [Square::E8, Square::E1] {
                for index in 0..PROMOTION_ROLES.len() {
                    let rect = layout.promotion_choice(to, index, 1.0);
                    assert!(
                        rect.x >= 0.0 && rect.x + rect.w <= width,
                        "{to} choice {index} leaves horizontal bounds",
                    );
                    assert!(
                        rect.y >= 0.0 && rect.y + rect.h <= height,
                        "{to} choice {index} leaves vertical bounds",
                    );
                    assert!(
                        rect.y + rect.h <= layout.origin.y
                            || rect.y >= layout.origin.y + 8.0 * layout.square,
                        "{to} choice {index} overlaps the board",
                    );
                }
            }
        }
    }

    #[test]
    fn flipped_layout_keeps_square_hit_testing_in_sync() {
        let layout = BoardLayout::new_oriented(900.0, 760.0, true);
        assert!(layout.flipped());
        for rank in 0..8 {
            for file in 0..8 {
                let square = Square::from_coords(File::new(file), Rank::new(rank));
                assert_eq!(layout.square_at(layout.center(square)), Some(square));
            }
        }
        assert!(layout.center(Square::A1).x > layout.center(Square::H1).x);
    }

    #[test]
    fn board_turn_scale_collapses_at_the_midpoint() {
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        assert!((layout.with_flip(0.0).turn_scale() - 1.0).abs() < 1e-6);
        assert!(layout.with_flip(0.5).turn_scale().abs() < 1e-6);
        assert!((layout.with_flip(1.0).turn_scale() - 1.0).abs() < 1e-6);
    }
}
