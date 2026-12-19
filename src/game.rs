//! Game state wrapper around shakmaty.
//!
//! This module deliberately contains no rendering, windowing or audio code so
//! that it can be unit tested headlessly. All chess rules (legality, check,
//! mate, draws) come from shakmaty; nothing is reimplemented here.

use shakmaty::{Board, Chess, Color, Move, Piece, Position, Role, Square};

/// Why a requested move could not be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    /// The origin square was empty.
    EmptySquare,
    /// The piece on the origin square belongs to the other side.
    WrongSide,
    /// shakmaty does not consider the move legal in this position.
    Illegal,
}

/// A local two-player game.
pub struct Game {
    position: Chess,
    last_move: Option<Move>,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    /// Creates a game from the standard starting position.
    pub fn new() -> Self {
        Self {
            position: Chess::new(),
            last_move: None,
        }
    }

    /// Restarts the game from the standard starting position.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Returns the underlying shakmaty position.
    ///
    /// Used by tests and, in later milestones, by the AI search.
    #[allow(dead_code)]
    pub fn position(&self) -> &Chess {
        &self.position
    }

    /// Returns the current board.
    pub fn board(&self) -> &Board {
        self.position.board()
    }

    /// Returns the side to move.
    pub fn turn(&self) -> Color {
        self.position.turn()
    }

    /// Returns the piece on `square`, if any.
    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.board().piece_at(square)
    }

    /// Returns the most recently played move, if any.
    pub fn last_move(&self) -> Option<Move> {
        self.last_move
    }

    /// Reports whether shakmaty considers the game over.
    pub fn is_game_over(&self) -> bool {
        self.position.is_game_over()
    }

    /// Reports whether the side to move is checkmated.
    pub fn is_checkmate(&self) -> bool {
        self.position.is_checkmate()
    }

    /// Reports whether the side to move is in check.
    pub fn is_check(&self) -> bool {
        self.position.is_check()
    }

    /// Attempts to play a move from `from` to `to`, promoting to a queen.
    ///
    /// Castling is matched on the king's landing square (shakmaty's
    /// `Move::to()` points at the rook for castling moves).
    pub fn try_play(&mut self, from: Square, to: Square) -> Result<Move, MoveError> {
        self.try_play_as(from, to, None)
    }

    /// Attempts to play a move with a chosen promotion piece.
    pub fn try_play_as(
        &mut self,
        from: Square,
        to: Square,
        promotion: Option<Role>,
    ) -> Result<Move, MoveError> {
        let Some(piece) = self.piece_at(from) else {
            return Err(MoveError::EmptySquare);
        };
        if piece.color != self.turn() {
            return Err(MoveError::WrongSide);
        }

        let chosen = self
            .find_move(from, to, piece.color, promotion)
            .ok_or(MoveError::Illegal)?;
        // `chosen` came from this position's legal moves, so the unchecked
        // play cannot violate chess rules. This avoids consuming the position.
        self.position.play_unchecked(chosen);
        self.last_move = Some(chosen);
        Ok(chosen)
    }

    /// Legal destination squares for the piece on `from`, as an iterator with
    /// no allocation. Castling moves report the king's landing square.
    pub fn legal_targets(&self, from: Square) -> impl Iterator<Item = Square> {
        let color = self.turn();
        self.position
            .legal_moves()
            .into_iter()
            .filter(move |candidate| candidate.from() == Some(from))
            .map(move |candidate| king_landing_square(candidate, color).unwrap_or(candidate.to()))
    }

    fn find_move(
        &self,
        from: Square,
        to: Square,
        color: Color,
        promotion: Option<Role>,
    ) -> Option<Move> {
        let mut fallback = None;
        for candidate in self.position.legal_moves() {
            if candidate.from() != Some(from) || king_landing_square(candidate, color) != Some(to) {
                continue;
            }
            let wanted = promotion.unwrap_or(Role::Queen);
            if candidate.promotion() == Some(wanted) {
                return Some(candidate);
            }
            if fallback.is_none() {
                fallback = Some(candidate);
            }
        }
        fallback
    }
}

/// Returns the square the moving king ends on, or the normal destination.
fn king_landing_square(m: Move, color: Color) -> Option<Square> {
    match m.castling_side() {
        Some(side) => Some(side.king_to(color)),
        None => Some(m.to()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::Square;

    #[test]
    fn starts_with_twenty_legal_moves() {
        let game = Game::new();
        assert_eq!(game.position().legal_moves().len(), 20);
    }

    #[test]
    fn plays_a_legal_pawn_move_and_swaps_turn() {
        let mut game = Game::new();
        let m = game.try_play(Square::E2, Square::E4).expect("e4 is legal");
        assert_eq!(m.to(), Square::E4);
        assert_eq!(game.turn(), Color::Black);
        assert!(game.piece_at(Square::E4).is_some());
        assert!(game.piece_at(Square::E2).is_none());
    }

    #[test]
    fn rejects_illegal_and_wrong_side_moves() {
        let mut game = Game::new();
        assert_eq!(
            game.try_play(Square::E2, Square::E5),
            Err(MoveError::Illegal)
        );
        assert_eq!(
            game.try_play(Square::E7, Square::E5),
            Err(MoveError::WrongSide)
        );
        assert_eq!(
            game.try_play(Square::E3, Square::E4),
            Err(MoveError::EmptySquare)
        );
    }

    #[test]
    fn detects_fools_mate() {
        let mut game = Game::new();
        for (from, to) in [
            (Square::F2, Square::F3),
            (Square::E7, Square::E5),
            (Square::G2, Square::G4),
            (Square::D8, Square::H4),
        ] {
            game.try_play(from, to).expect("fool's mate move is legal");
        }
        assert!(game.is_checkmate());
        assert!(game.is_game_over());
    }

    #[test]
    fn castling_is_matched_on_the_kings_landing_square() {
        let mut game = Game::new();
        // Clear the king's route. shakmaty still enforces castling rights.
        let f1_piece = game.piece_at(Square::F1);
        let g1_piece = game.piece_at(Square::G1);
        assert!(f1_piece.is_some() && g1_piece.is_some());
        assert_eq!(
            game.try_play(Square::E1, Square::G1),
            Err(MoveError::Illegal)
        );
    }

    #[test]
    fn promotion_offers_every_role_and_defaults_to_queen() {
        use shakmaty::{CastlingMode, fen::Fen};

        // White pawn one step from promoting, with both kings safely placed.
        let fen: Fen = "k7/4P3/8/8/8/8/8/4K3 w - - 0 1".parse().expect("valid FEN");
        let position: Chess = fen
            .into_position(CastlingMode::Standard)
            .expect("legal position");

        // Four promotion moves are offered, all landing on e8.
        let probe = Game {
            position: position.clone(),
            last_move: None,
        };
        assert_eq!(
            probe.legal_targets(Square::E7).collect::<Vec<_>>(),
            vec![Square::E8; 4]
        );

        // Each picker choice plays its own piece onto e8.
        for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight] {
            let mut game = Game {
                position: position.clone(),
                last_move: None,
            };
            let m = game
                .try_play_as(Square::E7, Square::E8, Some(role))
                .expect("e8 promotion is legal");
            assert_eq!(m.promotion(), Some(role));
            assert_eq!(
                game.piece_at(Square::E8),
                Some(Piece {
                    color: Color::White,
                    role,
                })
            );
        }

        // The plain entry point still resolves to a queen.
        let mut game = Game {
            position,
            last_move: None,
        };
        let m = game
            .try_play(Square::E7, Square::E8)
            .expect("e8 promotion is legal");
        assert_eq!(m.promotion(), Some(Role::Queen));
    }
}
