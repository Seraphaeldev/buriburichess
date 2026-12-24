//! Mouse and keyboard handling. Input only selects squares and sends moves to
//! `Game`; all legality decisions stay in `game.rs`.

use macroquad::input::{
    KeyCode, MouseButton, is_key_pressed, is_mouse_button_pressed, is_mouse_button_released,
    mouse_position,
};
use macroquad::math::Vec2;
use shakmaty::{CastlingSide, Color as PieceColor, File, Piece, Rank, Role, Square};

use crate::anim::{Animations, MoveAnimation};
use crate::game::Game;
use crate::ui::board::{BoardLayout, PROMOTION_ROLES, ViewState};
use crate::ui::theme;

const DRAG_THRESHOLD: f32 = 7.0;

/// How a candidate move is treated before it reaches `Game`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    /// Commit the move normally.
    Allow,
    /// Commit the move, but report a wrong puzzle move to the caller.
    Wrong,
    /// Reject the move like an illegal one, leaving `Game` untouched.
    Reject,
}

/// Judges a candidate move before `Game` commits it.
type CommitFilter<'a> = &'a mut dyn FnMut(&Game, Square, Square, Option<Role>) -> CommitOutcome;

#[derive(Clone, Copy)]
enum DragState {
    Idle,
    /// `toggle` marks a press on the already-selected piece, which clears the
    /// selection on a stationary release but still allows dragging it.
    Pressed {
        from: Square,
        press: Vec2,
        toggle: bool,
    },
    Dragging {
        from: Square,
    },
}

/// A pawn move waiting for the player to choose its promotion piece.
#[derive(Clone, Copy)]
struct PromotionPending {
    from: Square,
    to: Square,
    mover: Piece,
    color: PieceColor,
    captured: Option<(Piece, Square, Vec2)>,
}

/// Persistent input state across frames.
pub struct InputState {
    selected: Option<Square>,
    drag: DragState,
    pointer: Vec2,
    hovered: Option<Square>,
    focus: Square,
    keyboard_focus: bool,
    pending_promotion: Option<PromotionPending>,
    rejected: Option<(Square, f64)>,
}

impl InputState {
    /// Creates an empty input state with the keyboard focus on e1.
    pub fn new() -> Self {
        Self {
            selected: None,
            drag: DragState::Idle,
            pointer: Vec2::ZERO,
            hovered: None,
            focus: Square::E1,
            keyboard_focus: false,
            pending_promotion: None,
            rejected: None,
        }
    }

    /// True while the promotion picker is waiting for a choice.
    pub fn is_promoting(&self) -> bool {
        self.pending_promotion.is_some()
    }

    /// Reads input for this frame, applies moves and queues their animations.
    ///
    /// When `arrows_navigate` is true, Left/Right are reserved for history
    /// navigation and do not move the keyboard focus.
    pub fn update(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
        arrows_navigate: bool,
    ) {
        let _ = self.update_filtered(
            game,
            layout,
            animations,
            now,
            arrows_navigate,
            |_, _, _, _| CommitOutcome::Allow,
        );
    }

    /// Like [`Self::update`], but asks `filter` about every candidate move
    /// before it reaches `Game`. Returns true when a move classified as
    /// [`CommitOutcome::Wrong`] was committed, so the caller can take it back.
    pub fn update_filtered<F>(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
        arrows_navigate: bool,
        filter: F,
    ) -> bool
    where
        F: FnMut(&Game, Square, Square, Option<Role>) -> CommitOutcome,
    {
        let mut filter = filter;
        self.update_inner(game, layout, animations, now, arrows_navigate, &mut filter)
    }

    fn update_inner(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
        arrows_navigate: bool,
        filter: CommitFilter<'_>,
    ) -> bool {
        self.pointer = mouse_position().into();
        self.hovered = layout.square_at(self.pointer);

        if is_key_pressed(KeyCode::Escape) {
            self.clear();
            return false;
        }

        if self.pending_promotion.is_some() {
            let role = if is_key_pressed(KeyCode::Key1) {
                Some(Role::Queen)
            } else if is_key_pressed(KeyCode::Key2) {
                Some(Role::Rook)
            } else if is_key_pressed(KeyCode::Key3) {
                Some(Role::Bishop)
            } else if is_key_pressed(KeyCode::Key4) {
                Some(Role::Knight)
            } else {
                None
            };
            if let Some(role) = role {
                return self.finish_promotion(game, layout, animations, role, now, filter);
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                let to = self
                    .pending_promotion
                    .map_or(Square::A1, |pending| pending.to);
                for (index, candidate) in PROMOTION_ROLES.iter().enumerate() {
                    if layout
                        .promotion_choice(to, index, theme::text_scale())
                        .contains(self.pointer)
                    {
                        return self
                            .finish_promotion(game, layout, animations, *candidate, now, filter);
                    }
                }
            }
            return false;
        }

        if !arrows_navigate && is_key_pressed(KeyCode::Left) {
            self.move_focus(-1, 0);
        }
        if !arrows_navigate && is_key_pressed(KeyCode::Right) {
            self.move_focus(1, 0);
        }
        if is_key_pressed(KeyCode::Up) {
            self.move_focus(0, 1);
        }
        if is_key_pressed(KeyCode::Down) {
            self.move_focus(0, -1);
        }
        let mut wrong = false;
        let mut keyboard_handled = false;
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            let before_ply = game.ply();
            let before_promotion = self.pending_promotion.is_some();
            wrong = self.on_activate(game, layout, animations, now, filter);
            keyboard_handled =
                game.ply() != before_ply || (!before_promotion && self.pending_promotion.is_some());
        }

        if !keyboard_handled && is_mouse_button_pressed(MouseButton::Left) {
            self.keyboard_focus = false;
            self.on_press(game, self.hovered, self.pointer);
        }

        // Movement is measured from the press itself, not the piece's center;
        // a click far from the center must not jump straight into a drag.
        if let DragState::Pressed { from, press, .. } = self.drag
            && self.pointer.distance(press) >= DRAG_THRESHOLD
        {
            self.drag = DragState::Dragging { from };
        }

        if is_mouse_button_released(MouseButton::Left) {
            if keyboard_handled {
                self.drag = DragState::Idle;
            } else {
                wrong |= self.on_release(game, layout, animations, self.hovered, now, filter);
            }
        }

        if game.is_game_over() {
            self.clear();
        }
        wrong
    }

    /// What the board should draw on top of the position this frame.
    pub fn view(&self) -> ViewState {
        ViewState {
            selected: self.selected,
            hovered: self.hovered,
            focus: self.keyboard_focus.then_some(self.focus),
            promotion: self
                .pending_promotion
                .map(|pending| (pending.to, pending.color)),
            rejected: self.rejected,
            hint: None,
        }
    }

    /// Returns the dragged piece's origin square and current screen position.
    pub fn dragged_piece(&self) -> Option<(Square, Vec2)> {
        match self.drag {
            DragState::Dragging { from } => Some((from, self.pointer)),
            DragState::Idle | DragState::Pressed { .. } => None,
        }
    }

    /// The square holding keyboard and assistive focus.
    pub fn focus_square(&self) -> Square {
        self.focus
    }

    /// Acts on `square` exactly as Enter does on the focused square. Used by
    /// assistive technology, so it also moves the visible focus there.
    pub fn activate_square(
        &mut self,
        square: Square,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
    ) -> bool {
        self.activate_square_filtered(square, game, layout, animations, now, |_, _, _, _| {
            CommitOutcome::Allow
        })
    }

    /// Like [`Self::activate_square`], but applies the same commit filter as
    /// [`Self::update_filtered`]. Returns true on a wrong puzzle move.
    pub fn activate_square_filtered<F>(
        &mut self,
        square: Square,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
        filter: F,
    ) -> bool
    where
        F: FnMut(&Game, Square, Square, Option<Role>) -> CommitOutcome,
    {
        // While the picker is open, assistive board actions must not silently
        // replace the pending promotion the way the update() guard prevents
        // for mouse and keyboard input.
        if self.pending_promotion.is_some() {
            return false;
        }
        self.focus = square;
        self.keyboard_focus = true;
        let mut filter = filter;
        self.on_activate(game, layout, animations, now, &mut filter)
    }

    /// Picks a promotion piece while the picker is open.
    pub fn choose_promotion(
        &mut self,
        role: Role,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
    ) {
        let _ =
            self.choose_promotion_filtered(role, game, layout, animations, now, |_, _, _, _| {
                CommitOutcome::Allow
            });
    }

    /// Like [`Self::choose_promotion`], but applies the puzzle commit filter.
    /// Returns true on a wrong puzzle move.
    pub fn choose_promotion_filtered<F>(
        &mut self,
        role: Role,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
        filter: F,
    ) -> bool
    where
        F: FnMut(&Game, Square, Square, Option<Role>) -> CommitOutcome,
    {
        if self.pending_promotion.is_some() {
            let mut filter = filter;
            return self.finish_promotion(game, layout, animations, role, now, &mut filter);
        }
        false
    }

    /// Dismisses an open promotion picker without playing a move.
    pub fn cancel_promotion(&mut self) {
        self.pending_promotion = None;
        self.selected = None;
    }

    /// Restarts the game and clears transient selection and animation state.
    pub fn restart(&mut self, game: &mut Game, animations: &mut Animations) {
        game.reset();
        animations.clear();
        self.clear();
    }

    fn move_focus(&mut self, file_delta: i32, rank_delta: i32) {
        let file = (self.focus.file().to_u32() as i32 + file_delta).clamp(0, 7);
        let rank = (self.focus.rank().to_u32() as i32 + rank_delta).clamp(0, 7);
        self.focus = Square::from_coords(File::new(file as u32), Rank::new(rank as u32));
        self.keyboard_focus = true;
    }

    fn own_piece_at(game: &Game, square: Square) -> bool {
        game.piece_at(square)
            .is_some_and(|piece| piece.color == game.turn())
    }

    /// Enter or Space acts on the keyboard-focused square like a click.
    fn on_activate(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        now: f64,
        filter: CommitFilter<'_>,
    ) -> bool {
        let square = self.focus;
        match self.selected {
            None => {
                if Self::own_piece_at(game, square) {
                    self.selected = Some(square);
                } else {
                    self.reject(square, now);
                }
                false
            }
            Some(from) if from == square => {
                self.clear();
                false
            }
            Some(_) if Self::own_piece_at(game, square) => {
                // Switching selection cancels any in-flight mouse gesture.
                self.selected = Some(square);
                self.drag = DragState::Idle;
                false
            }
            Some(from) => self.try_commit(game, layout, animations, from, square, now, filter),
        }
    }

    fn on_press(&mut self, game: &Game, hovered: Option<Square>, pointer: Vec2) {
        let Some(square) = hovered else {
            self.clear();
            return;
        };

        if self.selected == Some(square) {
            // A stationary click clears the selection; dragging still moves it.
            self.drag = DragState::Pressed {
                from: square,
                press: pointer,
                toggle: true,
            };
            return;
        }

        let from = match self.selected {
            Some(_) if Self::own_piece_at(game, square) => {
                // Switching to another own piece starts the drag from there.
                self.selected = Some(square);
                square
            }
            Some(from) => from,
            None => {
                if !Self::own_piece_at(game, square) {
                    self.clear();
                    return;
                }
                self.selected = Some(square);
                square
            }
        };

        self.drag = DragState::Pressed {
            from,
            press: pointer,
            toggle: false,
        };
    }

    fn on_release(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        hovered: Option<Square>,
        now: f64,
        filter: CommitFilter<'_>,
    ) -> bool {
        let drag = self.drag;
        self.drag = DragState::Idle;
        let (from, toggle) = match drag {
            DragState::Pressed { from, toggle, .. } => (from, toggle),
            DragState::Dragging { from } => (from, false),
            DragState::Idle => return false,
        };

        let Some(to) = hovered else {
            if matches!(drag, DragState::Pressed { .. }) && !toggle {
                self.selected = Some(from);
            } else {
                self.selected = None;
            }
            return false;
        };

        if toggle && to == from {
            self.selected = None;
            return false;
        }

        self.try_commit(game, layout, animations, from, to, now, filter)
    }

    /// Validates the move shape, opens the promotion picker if needed, then
    /// plays through `Game` and queues the resulting animation.
    #[allow(clippy::too_many_arguments)]
    fn try_commit(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        from: Square,
        to: Square,
        now: f64,
        filter: CommitFilter<'_>,
    ) -> bool {
        if to == from {
            self.selected = Some(from);
            return false;
        }
        let Some(mover) = game.piece_at(from) else {
            self.clear();
            return false;
        };
        let color = game.turn();
        let is_pawn = mover.role == Role::Pawn;
        let captured = Self::capture_snapshot(game, layout, from, to, is_pawn);

        let promotion_rank = if color == PieceColor::White {
            Rank::Eighth
        } else {
            Rank::First
        };
        // A pawn reaching the last rank is only promoting if shakmaty offers a
        // legal move there; e.g. a2-a8 from the start must open no picker.
        if is_pawn
            && to.rank() == promotion_rank
            && game.legal_targets(from).any(|target| target == to)
        {
            self.pending_promotion = Some(PromotionPending {
                from,
                to,
                mover,
                color,
                captured,
            });
            return false;
        }

        let verdict = filter(game, from, to, None);
        if verdict == CommitOutcome::Reject {
            self.reject(to, now);
            self.selected = Some(from);
            return false;
        }

        let castling = castling_side(from, to, Some(mover));
        let rook = Self::rook_snapshot(game, castling, color);
        if game.try_play(from, to).is_err() {
            self.reject(to, now);
            self.selected = Some(from);
            return false;
        }

        self.selected = None;
        let landing = castling.map_or(to, |side| side.king_to(color));
        Self::queue_move(
            animations,
            mover,
            from,
            layout.center(from),
            layout.center(landing),
            landing,
            captured,
            now,
        );
        if let Some((rook_piece, rook_from, rook_to)) = rook {
            Self::queue_move(
                animations,
                rook_piece,
                rook_from,
                layout.center(rook_from),
                layout.center(rook_to),
                rook_to,
                None,
                now,
            );
        }
        if game.is_check() {
            animations.check(now);
        }
        if game.is_checkmate() {
            animations.shake(now);
        }
        verdict == CommitOutcome::Wrong
    }

    fn finish_promotion(
        &mut self,
        game: &mut Game,
        layout: &BoardLayout,
        animations: &mut Animations,
        role: Role,
        now: f64,
        filter: CommitFilter<'_>,
    ) -> bool {
        let Some(pending) = self.pending_promotion.take() else {
            return false;
        };
        let verdict = filter(game, pending.from, pending.to, Some(role));
        if verdict == CommitOutcome::Reject
            || game
                .try_play_as(pending.from, pending.to, Some(role))
                .is_err()
        {
            self.reject(pending.to, now);
            self.clear();
            return false;
        }
        self.selected = None;
        Self::queue_move(
            animations,
            pending.mover,
            pending.from,
            layout.center(pending.from),
            layout.center(pending.to),
            pending.to,
            pending.captured,
            now,
        );
        if game.is_check() {
            animations.check(now);
        }
        if game.is_checkmate() {
            animations.shake(now);
        }
        verdict == CommitOutcome::Wrong
    }

    fn capture_snapshot(
        game: &Game,
        layout: &BoardLayout,
        from: Square,
        to: Square,
        is_pawn: bool,
    ) -> Option<(Piece, Square, Vec2)> {
        match game.piece_at(to) {
            Some(piece) => Some((piece, to, layout.center(to))),
            None if is_pawn && from.file() != to.file() => {
                let square = Square::from_coords(to.file(), from.rank());
                game.piece_at(square)
                    .map(|piece| (piece, square, layout.center(square)))
            }
            None => None,
        }
    }

    fn rook_snapshot(
        game: &Game,
        castling: Option<CastlingSide>,
        color: PieceColor,
    ) -> Option<(Piece, Square, Square)> {
        let side = castling?;
        let back_rank = if color == PieceColor::White {
            Rank::First
        } else {
            Rank::Eighth
        };
        let rook_from = Square::from_coords(side.rook_to_file(), back_rank);
        Some((game.piece_at(rook_from)?, rook_from, side.rook_to(color)))
    }

    #[allow(clippy::too_many_arguments)]
    fn queue_move(
        animations: &mut Animations,
        piece: Piece,
        origin: Square,
        from: Vec2,
        to: Vec2,
        landing: Square,
        capture: Option<(Piece, Square, Vec2)>,
        now: f64,
    ) {
        // En passant captures a piece on a square other than `landing`, so
        // retire any slide ending on that captured square too.
        let captured_square = capture.map_or(landing, |(_, square, _)| square);
        animations.retire_slides_on(&[origin, landing, captured_square]);
        animations.push(MoveAnimation::new(piece, from, to, landing, capture, now));
    }

    fn reject(&mut self, square: Square, now: f64) {
        self.rejected = Some((square, now));
    }

    pub fn clear(&mut self) {
        self.selected = None;
        self.drag = DragState::Idle;
        self.keyboard_focus = false;
        self.pending_promotion = None;
    }
}

/// Recognizes a castling move from the squares the user picked.
fn castling_side(from: Square, to: Square, mover: Option<Piece>) -> Option<CastlingSide> {
    let mover = mover?;
    if mover.role != Role::King || from.file() != File::E {
        return None;
    }
    match to.file() {
        File::G => Some(CastlingSide::KingSide),
        File::C => Some(CastlingSide::QueenSide),
        _ => None,
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn illegal_pawn_move_to_the_last_rank_does_not_open_the_picker() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();

        // a2-a8 is not a legal move from the start position. It must be
        // rejected like any other illegal move, not wait for a promotion choice.
        input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::A2,
            Square::A8,
            1.0,
            &mut |_, _, _, _| CommitOutcome::Allow,
        );
        assert!(input.pending_promotion.is_none());
        assert!(input.rejected.is_some());
    }

    #[test]
    fn assistive_board_actions_do_not_replace_a_pending_promotion() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        input.pending_promotion = Some(PromotionPending {
            from: Square::E7,
            to: Square::E8,
            mover: Piece {
                color: PieceColor::White,
                role: Role::Pawn,
            },
            color: PieceColor::White,
            captured: None,
        });

        input.activate_square(Square::D8, &mut game, &layout, &mut animations, 1.0);
        assert_eq!(
            input.pending_promotion.map(|pending| pending.to),
            Some(Square::E8)
        );
    }

    #[test]
    fn clicking_another_own_piece_switches_selection() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let mut filter = |_: &Game, _: Square, _: Square, _: Option<Role>| CommitOutcome::Allow;

        input.on_press(&game, Some(Square::E2), layout.center(Square::E2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::E2),
            1.0,
            &mut filter,
        );
        assert_eq!(input.view().selected, Some(Square::E2));

        // Clicking d2 must switch to d2, not try to move e2 onto d2.
        input.on_press(&game, Some(Square::D2), layout.center(Square::D2));
        assert_eq!(input.view().selected, Some(Square::D2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::D2),
            1.0,
            &mut filter,
        );
        assert_eq!(input.view().selected, Some(Square::D2));
        assert_eq!(game.ply(), 0);

        // Pressing the selected piece and releasing on a destination moves it.
        input.on_press(&game, Some(Square::D2), layout.center(Square::D2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::D4),
            1.0,
            &mut filter,
        );
        assert_eq!(game.ply(), 1);
        assert_eq!(input.view().selected, None);
    }

    #[test]
    fn stationary_click_on_the_selected_piece_clears_it() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let mut filter = |_: &Game, _: Square, _: Square, _: Option<Role>| CommitOutcome::Allow;

        input.on_press(&game, Some(Square::E2), layout.center(Square::E2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::E2),
            1.0,
            &mut filter,
        );
        assert_eq!(input.view().selected, Some(Square::E2));

        input.on_press(&game, Some(Square::E2), layout.center(Square::E2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::E2),
            1.0,
            &mut filter,
        );
        assert_eq!(input.view().selected, None);
        assert_eq!(game.ply(), 0);
    }

    #[test]
    fn activating_another_own_piece_cancels_a_pressed_gesture() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let mut filter = |_: &Game, _: Square, _: Square, _: Option<Role>| CommitOutcome::Allow;

        input.on_press(&game, Some(Square::E2), layout.center(Square::E2));
        assert!(!input.activate_square(Square::D2, &mut game, &layout, &mut animations, 1.0));
        assert_eq!(input.view().selected, Some(Square::D2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::E4),
            1.0,
            &mut filter,
        );
        assert_eq!(game.ply(), 0);
        assert_eq!(input.view().selected, Some(Square::D2));
    }

    #[test]
    fn activating_another_own_piece_cancels_a_drag_gesture() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let mut filter = |_: &Game, _: Square, _: Square, _: Option<Role>| CommitOutcome::Allow;

        input.selected = Some(Square::E2);
        input.drag = DragState::Dragging { from: Square::E2 };
        assert!(!input.activate_square(Square::D2, &mut game, &layout, &mut animations, 1.0));
        assert_eq!(input.view().selected, Some(Square::D2));
        input.on_release(
            &mut game,
            &layout,
            &mut animations,
            Some(Square::E4),
            1.0,
            &mut filter,
        );
        assert_eq!(game.ply(), 0);
        assert_eq!(input.view().selected, Some(Square::D2));
    }

    #[test]
    fn activating_another_own_piece_switches_selection() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();

        assert!(!input.activate_square(Square::E2, &mut game, &layout, &mut animations, 1.0));
        assert_eq!(input.view().selected, Some(Square::E2));
        assert!(!input.activate_square(Square::D2, &mut game, &layout, &mut animations, 1.0));
        assert_eq!(input.view().selected, Some(Square::D2));
        assert_eq!(game.ply(), 0);
        assert!(!input.activate_square(Square::D4, &mut game, &layout, &mut animations, 1.0));
        assert_eq!(game.ply(), 1);
        assert_eq!(input.view().selected, None);
    }

    #[test]
    fn replacing_a_move_after_go_back_advances_the_current_ply() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::E2,
            Square::E4,
            1.0,
            &mut |_, _, _, _| CommitOutcome::Allow,
        );
        game.go_back();
        let before_ply = game.ply();
        let before_count = game.ply_count();
        input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::D2,
            Square::D4,
            1.0,
            &mut |_, _, _, _| CommitOutcome::Allow,
        );
        assert_eq!(game.ply_count(), before_count);
        assert_eq!(game.ply(), before_ply + 1);
    }

    #[test]
    fn a_fast_capture_retires_the_still_sliding_pawn_animation() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let mut filter = |_: &Game, _: Square, _: Square, _: Option<Role>| CommitOutcome::Allow;

        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::E2,
            Square::E4,
            1.0,
            &mut filter
        ));
        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::E7,
            Square::E5,
            1.0,
            &mut filter
        ));
        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::G1,
            Square::F3,
            1.0,
            &mut filter
        ));
        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::B8,
            Square::C6,
            1.0,
            &mut filter
        ));
        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::F3,
            Square::E5,
            1.0,
            &mut filter
        ));
        assert_eq!(
            animations
                .moves()
                .filter(|animation| animation.covers(Square::E5))
                .count(),
            1
        );

        // Nxe5 arrives before the Nf3-e5 slide finishes.
        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::C6,
            Square::E5,
            1.1,
            &mut filter
        ));
        let on_e5: Vec<_> = animations
            .moves()
            .filter(|animation| animation.covers(Square::E5))
            .collect();
        assert_eq!(on_e5.len(), 1);
        assert_eq!(on_e5[0].piece().role, Role::Knight);
        assert_eq!(on_e5[0].piece().color, PieceColor::Black);
        assert!(on_e5[0].captured_frame(1.1).is_some());
        assert!(
            animations
                .moves()
                .all(|animation| animation.piece().color != PieceColor::White
                    || animation.piece().role != Role::Knight)
        );
    }

    #[test]
    fn en_passant_retires_the_slide_on_the_captured_square() {
        let mut game =
            Game::from_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").expect("valid en passant FEN");
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let mut filter = |_: &Game, _: Square, _: Square, _: Option<Role>| CommitOutcome::Allow;

        // The black pawn's d7-d5 slide is still in flight.
        let black_pawn = Piece {
            color: PieceColor::Black,
            role: Role::Pawn,
        };
        animations.push(MoveAnimation::new(
            black_pawn,
            layout.center(Square::D7),
            layout.center(Square::D5),
            Square::D5,
            None,
            1.0,
        ));

        assert!(!input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::E5,
            Square::D6,
            1.1,
            &mut filter
        ));
        let slides: Vec<_> = animations.moves().collect();
        assert_eq!(slides.len(), 1);
        assert_eq!(slides[0].piece().color, PieceColor::White);
        assert!(slides[0].covers(Square::D6));
        assert!(slides[0].captured_frame(1.1).is_some());
    }

    #[test]
    fn wrong_commit_verdict_is_reported_after_playing_the_move() {
        let mut game = Game::new();
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();

        let wrong = input.try_commit(
            &mut game,
            &layout,
            &mut animations,
            Square::E2,
            Square::E4,
            1.0,
            &mut |_, _, _, _| CommitOutcome::Wrong,
        );
        assert!(wrong);
        assert_eq!(game.ply(), 1);
        assert!(animations.moves_busy(1.0));
        game.go_back();
        assert_eq!(game.ply(), 0);
    }

    #[test]
    fn filtered_wrong_move_remains_last_for_takeback() {
        let mut game =
            Game::from_fen("7k/6pp/p7/8/8/8/5PPP/3R2K1 b - - 0 1").expect("valid puzzle FEN");
        game.try_play_uci("a6a5").expect("opponent's first move");
        let layout = BoardLayout::new_oriented(900.0, 760.0, false);
        let mut animations = Animations::new();
        let mut input = InputState::new();
        let filter = |probe: &Game, _: Square, _: Square, _: Option<Role>| {
            assert_eq!(probe.ply_count(), 2);
            CommitOutcome::Wrong
        };

        assert!(!input.activate_square_filtered(
            Square::D1,
            &mut game,
            &layout,
            &mut animations,
            1.0,
            filter,
        ));
        assert!(input.activate_square_filtered(
            Square::D2,
            &mut game,
            &layout,
            &mut animations,
            1.0,
            filter,
        ));
        assert_eq!(game.ply_count(), 3);
        game.go_end();
        assert!(game.truncate_last());
        assert_eq!(game.ply_count(), 2);
    }
}
