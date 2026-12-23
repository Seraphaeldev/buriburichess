//! Board rendering. Pieces come from individually authored PNG sprites that
//! are decoded once at startup; the board itself is drawn with vector shapes.

use macroquad::camera::{Camera2D, set_camera, set_default_camera};
use macroquad::color::{Color, WHITE};
use macroquad::math::{Rect, Vec2};
use macroquad::miniquad::window::screen_size;
use macroquad::shapes::{draw_circle, draw_rectangle, draw_rectangle_lines};
use macroquad::texture::{DrawTextureParams, RenderTarget, draw_texture_ex, render_target};
use macroquad::window::clear_background;
use shakmaty::{Color as PieceColor, File, Piece, Rank, Role, Square};

use crate::anim::Animations;
use crate::game::Game;
use crate::ui::pieces::PieceSprites;
use crate::ui::text;
use crate::ui::theme;

const BOARD_MARGIN: f32 = 28.0;
const BOARD_TOP_SPACE: f32 = 56.0;
const BOARD_BOTTOM_SPACE: f32 = 56.0;
const EDITOR_BOTTOM_SPACE: f32 = 150.0;
const PANEL_WIDTH: f32 = 300.0;
const PANEL_GAP: f32 = 16.0;
const FILE_LABELS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
const RANK_LABELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];
const REJECT_DURATION: f64 = 0.4;
const TRANSPARENT: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};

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
    /// Source square highlighted by a puzzle hint.
    pub hint: Option<Square>,
}

/// Maps screen coordinates to board squares and back.
#[derive(Clone, Copy)]
pub struct BoardLayout {
    origin: Vec2,
    square: f32,
    flipped: bool,
    panel: Rect,
}

impl BoardLayout {
    /// Computes a centered board with an explicit orientation (used by tests).
    #[cfg(test)]
    pub fn new_oriented(screen_width: f32, screen_height: f32, flipped: bool) -> Self {
        Self::new_with_space(
            screen_width,
            screen_height,
            flipped,
            0.0,
            BOARD_BOTTOM_SPACE,
        )
    }

    /// Computes a board with the wider right panel beside it, centering the
    /// board and panel together as one block.
    pub fn new_with_panel(screen_width: f32, screen_height: f32, flipped: bool) -> Self {
        let scale = theme::text_scale();
        Self::with_panel(
            screen_width,
            screen_height,
            flipped,
            scale,
            (PANEL_WIDTH * scale).min(340.0),
            PANEL_GAP * scale,
        )
    }

    /// Pure side-by-side layout calculation, including a compact fallback when
    /// the window is too narrow to fit the board and panel together.
    fn with_panel(
        screen_width: f32,
        screen_height: f32,
        flipped: bool,
        scale: f32,
        panel: f32,
        gap: f32,
    ) -> Self {
        let margins = 2.0 * BOARD_MARGIN * scale + gap + panel;
        // Keep at least 24px per square; below that stack the panel under the
        // board so controls remain reachable on narrow windows.
        if screen_width < margins + 8.0 * 24.0 * scale {
            let panel_h = (160.0 * scale).min((screen_height * 0.38).max(120.0 * scale));
            let bottom = panel_h + gap + BOARD_MARGIN * scale;
            let board = Self::with_space(screen_width, screen_height, flipped, 0.0, bottom);
            let board_bottom = board.origin.y + board.square * 8.0;
            let panel_rect = Rect::new(
                BOARD_MARGIN * scale,
                (board_bottom + gap).min((screen_height - panel_h).max(0.0)),
                (screen_width - 2.0 * BOARD_MARGIN * scale).max(8.0),
                (screen_height - (board_bottom + gap) - BOARD_MARGIN * scale)
                    .clamp(80.0 * scale, panel_h),
            );
            return Self {
                panel: panel_rect,
                ..board
            };
        }
        let available_width = screen_width - margins;
        let available_height =
            (screen_height - BOARD_TOP_SPACE * scale - BOARD_BOTTOM_SPACE * scale).max(8.0);
        let square = available_width.min(available_height) / 8.0;
        let board_size = square * 8.0;
        let group_width = board_size + gap + panel;
        let origin = Vec2::new(
            (screen_width - group_width) * 0.5,
            BOARD_TOP_SPACE * scale + (available_height - board_size) * 0.5,
        );
        Self {
            origin,
            square,
            flipped,
            panel: Rect::new(origin.x + board_size + gap, origin.y, panel, board_size),
        }
    }

    /// Rectangle occupied by the right-hand panel.
    pub fn panel_rect(&self) -> Rect {
        self.panel
    }

    /// Computes a board with room for the editor palette below it.
    pub fn new_editor(screen_width: f32, screen_height: f32, flipped: bool) -> Self {
        Self::new_with_space(
            screen_width,
            screen_height,
            flipped,
            0.0,
            EDITOR_BOTTOM_SPACE * theme::text_scale(),
        )
    }

    fn new_with_space(
        screen_width: f32,
        screen_height: f32,
        flipped: bool,
        sidebar_width: f32,
        bottom_space: f32,
    ) -> Self {
        Self::with_space(
            screen_width,
            screen_height,
            flipped,
            sidebar_width,
            bottom_space,
        )
    }

    fn with_space(
        screen_width: f32,
        screen_height: f32,
        flipped: bool,
        sidebar_width: f32,
        bottom_space: f32,
    ) -> Self {
        let available_width = (screen_width - 2.0 * BOARD_MARGIN - sidebar_width).max(8.0);
        let available_height = (screen_height - BOARD_TOP_SPACE - bottom_space).max(8.0);
        let square = available_width.min(available_height) / 8.0;
        let board_size = square * 8.0;
        let origin = Vec2::new(
            BOARD_MARGIN + (available_width - board_size) * 0.5,
            BOARD_TOP_SPACE + (available_height - board_size) * 0.5,
        );
        Self {
            origin,
            square,
            flipped,
            panel: Rect::new(0.0, 0.0, 0.0, 0.0),
        }
    }

    /// Returns whether the board is shown from Black's side.
    pub fn flipped(&self) -> bool {
        self.flipped
    }

    /// Returns a copy shifted by `offset` (used for screen shake).
    pub fn shifted(&self, offset: Vec2) -> Self {
        Self {
            origin: self.origin + offset,
            ..*self
        }
    }

    /// Top-left origin of the board.
    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    /// Size of one square in pixels.
    pub fn square(&self) -> f32 {
        self.square
    }

    /// Center of the board, used as the pivot for a turn.
    fn board_center(&self) -> Vec2 {
        Vec2::new(
            self.origin.x + 4.0 * self.square,
            self.origin.y + 4.0 * self.square,
        )
    }

    /// Rotates a point around the board's center.
    fn rotate(&self, point: Vec2, angle: f32) -> Vec2 {
        let center = self.board_center();
        let offset = point - center;
        center
            + Vec2::new(
                offset.x * angle.cos() - offset.y * angle.sin(),
                offset.x * angle.sin() + offset.y * angle.cos(),
            )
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

    /// Returns the screen-space center of `square`.
    pub fn center(&self, square: Square) -> Vec2 {
        let mut file = square.file().to_u32() as f32;
        let mut rank = square.rank().to_u32() as f32;
        if self.flipped() {
            file = 7.0 - file;
            rank = 7.0 - rank;
        }
        Vec2::new(
            self.origin.x + (file + 0.5) * self.square,
            self.origin.y + (7.0 - rank + 0.5) * self.square,
        )
    }

    /// Returns a piece's screen position part-way through a board turn.
    fn rotated_center(&self, square: Square, angle: f32) -> Vec2 {
        self.rotate(self.center(square), angle)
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
        self.draw_surface(game, sprites, view, animations, now, 1.0);
        self.draw_pieces(game, sprites, hidden, animations, now);
    }

    /// Draws everything on the board surface. Coordinates can be faded out
    /// while the surface itself is rendered to a texture for a turn.
    fn draw_surface(
        &self,
        game: &Game,
        sprites: &PieceSprites,
        view: ViewState,
        animations: &Animations,
        now: f64,
        coordinate_alpha: f32,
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
        if let Some(square) = view.hint {
            let center = self.center(square);
            let rect = Rect::new(
                center.x - self.square * 0.5,
                center.y - self.square * 0.5,
                self.square,
                self.square,
            );
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                Color {
                    a: 0.28,
                    ..theme::FOCUS
                },
            );
            draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 3.0 * scale, theme::FOCUS);
        }
        if let Some(square) = view.focus
            && view.hint != Some(square)
        {
            let center = self.center(square);
            draw_rectangle_lines(
                center.x - self.square * 0.5,
                center.y - self.square * 0.5,
                self.square,
                self.square,
                3.0 * scale,
                theme::FOCUS,
            );
        }
        self.draw_coordinates(coordinate_alpha);

        if let Some(pulse) = animations.check_pulse(now)
            && let Some(king) = game.board().king_of(game.turn())
        {
            let center = self.center(king);
            let rect = Rect::new(
                center.x - self.square * 0.5,
                center.y - self.square * 0.5,
                self.square,
                self.square,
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
                3.0 * scale,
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

    /// Draws pieces in their settled positions, including in-flight slides.
    fn draw_pieces(
        &self,
        game: &Game,
        sprites: &PieceSprites,
        hidden: Option<Square>,
        animations: &Animations,
        now: f64,
    ) {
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
    }

    /// Draws pieces along the turn's arc, kept upright so they stay readable.
    fn draw_turning_pieces(
        &self,
        game: &Game,
        sprites: &PieceSprites,
        animations: &Animations,
        angle: f32,
    ) {
        for rank in 0..8 {
            for file in 0..8 {
                let square = Square::from_coords(File::new(file), Rank::new(rank));
                if animations.covers(square) {
                    continue;
                }
                if let Some(piece) = game.piece_at(square) {
                    self.draw_sprite(sprites, self.rotated_center(square, angle), piece, 1.0, 1.0);
                }
            }
        }
    }

    /// Draws an editor board (no game state / highlights).
    pub fn draw_editor(&self, board: &shakmaty::Board, sprites: &PieceSprites) {
        self.draw_squares();
        self.draw_coordinates(1.0);
        for rank in 0..8 {
            for file in 0..8 {
                let square = Square::from_coords(File::new(file), Rank::new(rank));
                if let Some(piece) = board.piece_at(square) {
                    self.draw_sprite(sprites, self.center(square), piece, 1.0, 1.0);
                }
            }
        }
    }

    /// Draws a piece sprite at an arbitrary screen position (used while dragging).
    pub fn draw_piece_at(&self, sprites: &PieceSprites, center: Vec2, piece: Piece) {
        self.draw_sprite(sprites, center, piece, 1.0, 1.0);
    }

    fn draw_squares(&self) {
        for rank in 0..8 {
            for file in 0..8 {
                let color = if (file + rank) % 2 == 0 {
                    theme::BOARD_LIGHT
                } else {
                    theme::BOARD_DARK
                };
                let (screen_file, screen_rank) = if self.flipped() {
                    (7 - file, 7 - rank)
                } else {
                    (file, rank)
                };
                draw_rectangle(
                    self.origin.x + screen_file as f32 * self.square,
                    self.origin.y + (7 - screen_rank) as f32 * self.square,
                    self.square,
                    self.square,
                    color,
                );
            }
        }
    }

    fn coord_color(square_is_light: bool, alpha: f32) -> Color {
        let base = if square_is_light {
            theme::BOARD_DARK
        } else {
            theme::BOARD_LIGHT
        };
        Color { a: alpha, ..base }
    }

    fn draw_coordinates(&self, alpha: f32) {
        self.draw_coordinates_oriented(alpha, self.flipped());
    }

    /// Draws in-board coordinates for an explicit orientation. During a turn
    /// the visible orientation flips halfway through the rotation.
    fn draw_coordinates_oriented(&self, alpha: f32, flipped: bool) {
        if alpha <= 0.0 {
            return;
        }
        // Lichess-style coordinates: inside the board, alternating by square color.
        let font_size = (self.square * 0.16).max(8.0);
        let pad = self.square * 0.04;
        for index in 0..8u32 {
            let file = if flipped { 7 - index } else { index };
            let rank = if flipped { index } else { 7 - index };
            let bottom_rank: u32 = if flipped { 7 } else { 0 };
            let left_file: u32 = if flipped { 7 } else { 0 };

            let file_label = FILE_LABELS[file as usize];
            let file_width = text::measure(file_label, font_size);
            let file_square_is_light = (file + bottom_rank).is_multiple_of(2);
            let file_color = Self::coord_color(file_square_is_light, alpha);
            text::draw(
                file_label,
                self.origin.x + (index as f32 + 1.0) * self.square - file_width - pad,
                self.origin.y + 8.0 * self.square - pad,
                font_size,
                file_color,
            );

            let rank_label = RANK_LABELS[rank as usize];
            let rank_square_is_light = (left_file + rank).is_multiple_of(2);
            let rank_color = Self::coord_color(rank_square_is_light, alpha);
            text::draw(
                rank_label,
                self.origin.x + pad,
                self.origin.y + index as f32 * self.square + font_size + pad * 0.5,
                font_size,
                rank_color,
            );
        }
    }

    fn draw_highlight(&self, square: Square, color: Color) {
        let center = self.center(square);
        draw_rectangle(
            center.x - self.square * 0.5,
            center.y - self.square * 0.5,
            self.square,
            self.square,
            color,
        );
    }

    fn draw_legal_moves(&self, game: &Game, from: Square) {
        for target in game.legal_targets(from) {
            let center = self.center(target);
            draw_circle(center.x, center.y, self.square * 0.12, theme::LEGAL);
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
        let center = self.center(square);
        let alpha = ((1.0 - elapsed / REJECT_DURATION) * 255.0) as f32;
        draw_rectangle_lines(
            center.x - self.square * 0.5,
            center.y - self.square * 0.5,
            self.square,
            self.square,
            3.0 * scale,
            Color {
                a: alpha,
                ..theme::REJECT
            },
        );
    }

    fn draw_promotion(&self, sprites: &PieceSprites, to: Square, color: PieceColor, scale: f32) {
        for (index, role) in PROMOTION_ROLES.iter().enumerate() {
            let rect = self.promotion_choice(to, index, scale);
            draw_rectangle(
                rect.x - 5.0,
                rect.y - 5.0,
                rect.w + 10.0,
                rect.h + 10.0,
                theme::GAME_BG,
            );
            draw_rectangle_lines(
                rect.x - 5.0,
                rect.y - 5.0,
                rect.w + 10.0,
                rect.h + 10.0,
                2.0,
                theme::FOCUS,
            );
            let center = Vec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.45);
            self.draw_sprite(sprites, center, Piece { color, role: *role }, 1.0, 0.7);
            let key = (index + 1).to_string();
            let key_size = (11.0 * scale).max(9.0);
            let key_width = text::measure(&key, key_size);
            text::draw(
                &key,
                rect.x + rect.w - key_width - 2.0,
                rect.y + rect.h - 2.0,
                key_size,
                theme::TEXT,
            );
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
        let size = self.square * scale;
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

/// Renders the board surface to a texture so it can rotate smoothly between
/// players. The texture is reused across frames and resized with the window.
pub struct BoardTurnRenderer {
    target: Option<RenderTarget>,
}

impl Default for BoardTurnRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl BoardTurnRenderer {
    /// Creates an empty render surface.
    pub fn new() -> Self {
        Self { target: None }
    }

    /// Draws a board mid-turn. `angle` is the surface rotation in radians;
    /// pieces follow the arc but stay upright.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        layout: &BoardLayout,
        game: &Game,
        sprites: &PieceSprites,
        view: ViewState,
        _hidden: Option<Square>,
        animations: &Animations,
        now: f64,
        angle: f32,
    ) {
        let (width, height) = screen_size();
        if width < 1.0 || height < 1.0 {
            return;
        }
        let needs_target = self.target.as_ref().is_none_or(|target| {
            (target.texture.width() - width).abs() > 1.0
                || (target.texture.height() - height).abs() > 1.0
        });
        if needs_target {
            self.target = Some(render_target(width as u32, height as u32));
        }
        let Some(target) = self.target.as_ref() else {
            return;
        };

        let mut camera = Camera2D::from_display_rect(Rect::new(
            0.0,
            0.0,
            macroquad::window::screen_width(),
            macroquad::window::screen_height(),
        ));
        camera.render_target = Some(target.clone());
        set_camera(&camera);
        clear_background(TRANSPARENT);
        layout.draw_surface(game, sprites, view, animations, now, 0.0);
        set_default_camera();

        clear_background(theme::BACKGROUND);
        let screen = Vec2::new(
            macroquad::window::screen_width(),
            macroquad::window::screen_height(),
        );
        draw_texture_ex(
            &target.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(screen),
                rotation: angle,
                pivot: Some(layout.board_center()),
                flip_y: true,
                ..Default::default()
            },
        );
        layout.draw_turning_pieces(game, sprites, animations, angle);
        // The board's labels stay upright and fade through the edge-on frame,
        // switching to the destination orientation once past 90 degrees.
        let visible_flipped = if angle < std::f32::consts::FRAC_PI_2 {
            layout.flipped()
        } else {
            !layout.flipped()
        };
        layout.draw_coordinates_oriented(angle.cos().abs(), visible_flipped);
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
    fn narrow_window_keeps_the_board_inside_the_viewport() {
        let scale = 0.8;
        let panel = (PANEL_WIDTH * scale).min(340.0);
        let gap = PANEL_GAP * scale;
        let layout = BoardLayout::with_panel(240.0, 500.0, false, scale, panel, gap);
        assert!(layout.origin().x >= 0.0);
        assert!(layout.origin().x + 8.0 * layout.square <= 240.0);
        assert!(layout.square >= 24.0 * scale);
        let panel_rect = layout.panel_rect();
        assert!(panel_rect.x >= 0.0);
        assert!(panel_rect.y >= 0.0);
        assert!(panel_rect.x + panel_rect.w <= 240.0);
        assert!(panel_rect.y + panel_rect.h <= 500.0);

        // A size where the side-by-side layout fits keeps its centered group.
        let wide = BoardLayout::with_panel(900.0, 760.0, false, 1.0, PANEL_WIDTH, PANEL_GAP);
        assert!(wide.origin().x >= 0.0);
        assert!(wide.origin().x + 8.0 * wide.square + PANEL_GAP + PANEL_WIDTH <= 900.0);
        let wide_panel = wide.panel_rect();
        assert!(wide_panel.x + wide_panel.w <= 900.0);
        assert!(wide_panel.y + wide_panel.h <= 760.0);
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
    fn half_turn_lands_on_the_flipped_layout() {
        let white = BoardLayout::new_oriented(900.0, 760.0, false);
        let black = BoardLayout::new_oriented(900.0, 760.0, true);
        for rank in 0..8 {
            for file in 0..8 {
                let square = Square::from_coords(File::new(file), Rank::new(rank));
                let rotated = white.rotated_center(square, std::f32::consts::PI);
                let expected = black.center(square);
                assert!(
                    (rotated - expected).length() < 1e-3,
                    "{square} does not land on its flipped center",
                );
            }
        }
    }

    #[test]
    fn zero_turn_keeps_pieces_in_place() {
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        for rank in 0..8 {
            for file in 0..8 {
                let square = Square::from_coords(File::new(file), Rank::new(rank));
                let rotated = layout.rotated_center(square, 0.0);
                assert!((rotated - layout.center(square)).length() < 1e-6);
            }
        }
    }

    #[test]
    fn turn_from_either_orientation_starts_at_its_own_side() {
        let white = BoardLayout::new_oriented(900.0, 760.0, false);
        let black = BoardLayout::new_oriented(900.0, 760.0, true);
        for (start, end) in [(&white, &black), (&black, &white)] {
            for rank in 0..8 {
                for file in 0..8 {
                    let square = Square::from_coords(File::new(file), Rank::new(rank));
                    assert!(
                        (start.rotated_center(square, 0.0) - start.center(square)).length() < 1e-6
                    );
                    let rotated = start.rotated_center(square, std::f32::consts::PI);
                    assert!(
                        (rotated - end.center(square)).length() < 1e-3,
                        "{square} does not land on the opposite orientation",
                    );
                }
            }
        }
    }
}
