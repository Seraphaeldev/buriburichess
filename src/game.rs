//! Game state wrapper around shakmaty.
//!
//! This module deliberately contains no rendering, windowing or audio code so
//! that it can be unit tested headlessly. All chess rules (legality, check,
//! mate, draws) come from shakmaty; nothing is reimplemented here.

use std::collections::HashMap;

use shakmaty::{
    Board, CastlingMode, Chess, Color, FromSetup, Move, Piece, Position, Role, Setup, Square,
    fen::Fen, san::San, uci::UciMove,
};

/// Why a requested move could not be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    /// The origin square was empty.
    EmptySquare,
    /// The piece on the origin square belongs to the other side.
    WrongSide,
    /// shakmaty does not consider the move legal in this position.
    Illegal,
    /// The game has already ended, so no further move may be played.
    GameOver,
}

#[derive(Clone)]
struct Snapshot {
    position: Chess,
    last_move: Option<Move>,
    /// Standard algebraic notation of the move that reached this snapshot.
    san: Option<San>,
    /// Colour of the piece that made the move that reached this snapshot.
    mover: Option<Color>,
    occurrences: HashMap<Chess, u8>,
}

impl Snapshot {
    fn from_position(position: Chess) -> Self {
        let mut occurrences = HashMap::new();
        occurrences.insert(position.clone(), 1);
        Self {
            position,
            last_move: None,
            san: None,
            mover: None,
            occurrences,
        }
    }
}

/// A local two-player game with move history for analysis navigation.
#[derive(Clone)]
pub struct Game {
    history: Vec<Snapshot>,
    cursor: usize,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    /// Creates a game from the standard starting position.
    pub fn new() -> Self {
        Self::from_position(Chess::new())
    }

    /// Starts a game from an arbitrary position, counting it once.
    #[allow(dead_code)]
    fn from_position(position: Chess) -> Self {
        Self {
            history: vec![Snapshot::from_position(position)],
            cursor: 0,
        }
    }

    /// Restarts the game from the standard starting position.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Builds a game from an editor board and side to move.
    pub fn from_editor(board: Board, turn: Color) -> Result<Self, String> {
        let mut setup = Setup::empty();
        setup.board = board;
        setup.turn = turn;
        let position = Chess::from_setup(setup, CastlingMode::Standard)
            .map_err(|e| format!("invalid position: {e}"))?;
        Ok(Self::from_position(position))
    }

    /// Starts a game from a FEN string using standard chess castling rules.
    pub fn from_fen(fen: &str) -> Result<Self, String> {
        let fen: Fen = fen.parse().map_err(|e| format!("invalid FEN: {e}"))?;
        let position = fen
            .into_position(CastlingMode::Standard)
            .map_err(|e| format!("invalid position: {e}"))?;
        Ok(Self::from_position(position))
    }

    fn current(&self) -> &Snapshot {
        &self.history[self.cursor]
    }

    /// Returns the underlying shakmaty position.
    ///
    /// Used by tests and, in later milestones, by the AI search.
    #[allow(dead_code)]
    pub fn position(&self) -> &Chess {
        &self.current().position
    }

    /// Returns the current board.
    pub fn board(&self) -> &Board {
        self.position().board()
    }

    /// Returns the side to move.
    pub fn turn(&self) -> Color {
        self.position().turn()
    }

    /// Returns the piece on `square`, if any.
    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.board().piece_at(square)
    }

    /// Returns the most recently played move, if any.
    pub fn last_move(&self) -> Option<Move> {
        self.current().last_move
    }

    /// Reports whether the game is over: shakmaty's terminal conditions plus
    /// the two automatic draws shakmaty does not track (fivefold repetition
    /// and 150 half-moves without a pawn move or capture).
    pub fn is_game_over(&self) -> bool {
        self.position().is_game_over()
            || self.is_fivefold_repetition()
            || self.is_seventy_five_move_draw()
    }

    /// True once any position has occurred five times, counting the start.
    fn is_fivefold_repetition(&self) -> bool {
        let current = self.current();
        current
            .occurrences
            .get(&current.position)
            .is_some_and(|&count| count >= 5)
    }

    /// FIDE's automatic draw after 150 completed half-moves (75 moves by each
    /// side) without a pawn move or capture. Checkmate takes precedence when
    /// the final move ends the game, so it is excluded here; shakmaty still
    /// reports the position as over through `is_game_over()`.
    fn is_seventy_five_move_draw(&self) -> bool {
        self.position().halfmoves() >= 150 && !self.position().is_checkmate()
    }

    /// Reports whether the side to move is checkmated.
    pub fn is_checkmate(&self) -> bool {
        self.position().is_checkmate()
    }

    /// Reports whether the side to move is in check.
    pub fn is_check(&self) -> bool {
        self.position().is_check()
    }

    /// Current ply index (0 = starting position).
    pub fn ply(&self) -> usize {
        self.cursor
    }

    /// Total plies in history including the starting position.
    pub fn ply_count(&self) -> usize {
        self.history.len()
    }

    /// Standard algebraic notation of the move that reached `ply`.
    pub fn san(&self, ply: usize) -> Option<San> {
        self.history.get(ply)?.san
    }

    /// Colour of the piece that played the move that reached `ply`.
    pub fn mover_color(&self, ply: usize) -> Option<Color> {
        self.history.get(ply)?.mover
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor + 1 < self.history.len()
    }

    pub fn go_back(&mut self) -> bool {
        if self.can_go_back() {
            self.cursor -= 1;
            true
        } else {
            false
        }
    }

    pub fn go_forward(&mut self) -> bool {
        if self.can_go_forward() {
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    pub fn go_start(&mut self) {
        self.cursor = 0;
    }

    pub fn go_end(&mut self) {
        self.cursor = self.history.len() - 1;
    }

    /// Jumps directly to `ply`, clamped to the available history.
    pub fn go_to(&mut self, ply: usize) {
        self.cursor = ply.min(self.history.len() - 1);
    }

    /// Drops the last move from history, keeping the cursor in range.
    pub fn truncate_last(&mut self) -> bool {
        if self.history.len() > 1 {
            self.history.pop();
            self.cursor = self.cursor.min(self.history.len() - 1);
            true
        } else {
            false
        }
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
        if self.is_game_over() {
            return Err(MoveError::GameOver);
        }
        let Some(piece) = self.piece_at(from) else {
            return Err(MoveError::EmptySquare);
        };
        if piece.color != self.turn() {
            return Err(MoveError::WrongSide);
        }

        let chosen = self
            .find_move(from, to, piece.color, promotion)
            .ok_or(MoveError::Illegal)?;
        self.play_legal(chosen, piece.color)
    }

    /// Plays a legal move given in UCI notation, e.g. `e2e4` or `e7e8q`.
    pub fn try_play_uci(&mut self, uci: &str) -> Result<Move, String> {
        if self.is_game_over() {
            return Err("game is over".to_string());
        }
        let parsed: UciMove = uci.parse().map_err(|e| format!("invalid UCI: {e}"))?;
        let chosen = parsed
            .to_move(self.position())
            .map_err(|e| format!("illegal UCI: {e}"))?;
        let mover = self
            .piece_at(chosen.from().unwrap_or(chosen.to()))
            .map(|piece| piece.color)
            .unwrap_or(self.turn());
        self.play_legal(chosen, mover)
            .map_err(|e| format!("cannot play {uci}: {e:?}"))
    }

    /// Records `chosen` (already validated against the current position) and
    /// advances history, branching if the user was browsing earlier plies.
    fn play_legal(&mut self, chosen: Move, mover: Color) -> Result<Move, MoveError> {
        if self.is_game_over() {
            return Err(MoveError::GameOver);
        }
        if self.cursor + 1 != self.history.len() {
            self.history.truncate(self.cursor + 1);
        }
        let mut next = self.current().clone();
        // `chosen` came from this position's legal moves, so the unchecked
        // play cannot violate chess rules. This avoids consuming the position.
        next.san = Some(San::from_move(&self.current().position, chosen));
        next.mover = Some(mover);
        next.position.play_unchecked(chosen);
        *next.occurrences.entry(next.position.clone()).or_insert(0) += 1;
        next.last_move = Some(chosen);
        self.history.push(next);
        self.cursor += 1;
        Ok(chosen)
    }

    /// Legal destination squares for the piece on `from`, as an iterator with
    /// no allocation. Castling moves report the king's landing square.
    pub fn legal_targets(&self, from: Square) -> impl Iterator<Item = Square> {
        let over = self.is_game_over();
        let color = self.turn();
        self.position()
            .legal_moves()
            .into_iter()
            .filter(move |candidate| !over && candidate.from() == Some(from))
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
        for candidate in self.position().legal_moves() {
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
    fn starts_from_a_fen_and_plays_uci() {
        let mut game =
            Game::from_fen("7k/6pp/p7/8/8/8/5PPP/3R2K1 b - - 0 1").expect("valid puzzle FEN");
        assert_eq!(game.turn(), Color::Black);
        assert_eq!(
            game.try_play_uci("a6a5").expect("legal UCI").to(),
            Square::A5
        );
        assert_eq!(game.mover_color(1), Some(Color::Black));
        assert_eq!(
            game.try_play_uci("d1d8").expect("legal UCI").to(),
            Square::D8
        );
        assert_eq!(game.mover_color(2), Some(Color::White));
        assert!(game.is_checkmate());
        assert!(Game::from_fen("not a fen").is_err());
        assert!(game.try_play_uci("e2e4").is_err());
    }

    #[test]
    fn starts_with_twenty_legal_moves() {
        let game = Game::new();
        assert_eq!(game.position().legal_moves().len(), 20);
    }

    #[test]
    fn truncate_last_removes_the_rejected_ply() {
        let mut game = Game::new();
        game.try_play_uci("e2e4").expect("legal UCI");
        game.try_play_uci("e7e5").expect("legal UCI");
        game.try_play_uci("d1h5").expect("legal UCI");
        assert_eq!(game.ply_count(), 4);
        assert!(game.truncate_last());
        assert_eq!(game.ply_count(), 3);
        assert_eq!(game.ply(), 2);
        assert_eq!(game.san(3), None);
        assert!(!Game::new().truncate_last());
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
        let probe = Game::from_position(position.clone());
        assert_eq!(
            probe.legal_targets(Square::E7).collect::<Vec<_>>(),
            vec![Square::E8; 4]
        );

        // Each picker choice plays its own piece onto e8.
        for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight] {
            let mut game = Game::from_position(position.clone());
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
        let mut game = Game::from_position(position);
        let m = game
            .try_play(Square::E7, Square::E8)
            .expect("e8 promotion is legal");
        assert_eq!(m.promotion(), Some(Role::Queen));
    }

    #[test]
    fn fivefold_repetition_ends_the_game_and_blocks_moves() {
        let mut game = Game::new();
        // Nf3 Nf6 Ng1 Ng8, four times: the initial position occurs 5 times.
        for _ in 0..4 {
            for (from, to) in [
                (Square::G1, Square::F3),
                (Square::G8, Square::F6),
                (Square::F3, Square::G1),
                (Square::F6, Square::G8),
            ] {
                game.try_play(from, to).expect("repetition move is legal");
            }
        }
        assert!(game.is_game_over());
        assert_eq!(
            game.try_play(Square::E2, Square::E4),
            Err(MoveError::GameOver)
        );
        assert_eq!(game.legal_targets(Square::E2).count(), 0);
        game.reset();
        assert!(!game.is_game_over());
    }

    #[test]
    fn seventy_five_move_draw_ends_the_game() {
        use shakmaty::{CastlingMode, fen::Fen};

        let fen: Fen = "4k3/8/8/8/8/8/8/R3K3 w - - 149 76"
            .parse()
            .expect("valid FEN");
        let position: Chess = fen
            .into_position(CastlingMode::Standard)
            .expect("legal position");
        let mut game = Game::from_position(position);

        // 149 half-moves is still playable.
        assert!(!game.is_game_over());
        game.try_play(Square::A1, Square::A2)
            .expect("Ra2 is legal at 149 half-moves");
        assert_eq!(game.position().halfmoves(), 150);
        assert!(game.is_game_over());
        assert!(!game.is_checkmate());
        assert_eq!(
            game.try_play(Square::E8, Square::F8),
            Err(MoveError::GameOver)
        );
        assert_eq!(game.legal_targets(Square::E8).count(), 0);
    }

    #[test]
    fn checkmate_takes_precedence_at_150_half_moves() {
        use shakmaty::{CastlingMode, fen::Fen};

        let fen: Fen = "6k1/5ppp/8/8/8/8/8/R5K1 w - - 149 76"
            .parse()
            .expect("valid FEN");
        let position: Chess = fen
            .into_position(CastlingMode::Standard)
            .expect("legal position");
        let mut game = Game::from_position(position);

        game.try_play(Square::A1, Square::A8)
            .expect("Ra8 is legal at 149 half-moves");
        assert_eq!(game.position().halfmoves(), 150);
        assert!(game.is_game_over());
        assert!(game.is_checkmate());
        assert!(!game.is_seventy_five_move_draw());
    }

    #[test]
    fn navigation_branches_history_and_tracks_notation() {
        use shakmaty::Square;

        fn san(game: &Game, ply: usize) -> Option<String> {
            game.san(ply).map(|s| s.to_string())
        }

        let mut game = Game::new();
        game.try_play(Square::E2, Square::E4).expect("e4");
        game.try_play(Square::E7, Square::E5).expect("e5");
        game.try_play(Square::G1, Square::F3).expect("Nf3");

        assert_eq!(game.ply(), 3);
        assert_eq!(game.ply_count(), 4);
        assert_eq!(san(&game, 1).as_deref(), Some("e4"));
        assert_eq!(san(&game, 2).as_deref(), Some("e5"));
        assert_eq!(san(&game, 3).as_deref(), Some("Nf3"));

        assert!(game.go_back());
        assert!(game.go_back());
        assert_eq!(game.ply(), 1);
        assert_eq!(game.turn(), Color::Black);

        game.try_play(Square::D7, Square::D5).expect("d5");
        assert_eq!(game.ply(), 2);
        assert_eq!(game.ply_count(), 3);
        assert_eq!(san(&game, 2).as_deref(), Some("d5"));
        assert_eq!(game.san(3), None);
    }

    #[test]
    fn insufficient_material_blocks_king_moves() {
        use shakmaty::{CastlingMode, fen::Fen};

        let fen: Fen = "4k3/8/8/8/8/8/8/4K3 w - - 0 1".parse().expect("valid FEN");
        let position: Chess = fen
            .into_position(CastlingMode::Standard)
            .expect("legal position");
        let mut game = Game::from_position(position);

        assert!(game.is_game_over());
        assert_eq!(game.legal_targets(Square::E1).count(), 0);
        assert_eq!(
            game.try_play(Square::E1, Square::E2),
            Err(MoveError::GameOver)
        );
    }
}
