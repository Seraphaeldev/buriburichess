//! Puzzle state machine, with no rendering, windowing or audio code.
//!
//! Puzzles use the Lichess format: a FEN followed by a list of UCI moves.
//! The first move belongs to the opponent and is played automatically; the
//! solver then plays the moves at odd indices (1, 3, ...). Legality, checks
//! and checkmate always come from shakmaty through [`crate::game::Game`].

use shakmaty::{Color, Position, Role, Square, fen::Fen, uci::UciMove};

use crate::game::Game;

/// Delay before the opponent's scripted reply after a correct move.
pub const REPLY_DELAY: f64 = 0.4;
/// Delay before a wrong move is taken back.
pub const TAKEBACK_DELAY: f64 = 0.55;
/// How long a short status message stays on screen after the triggering event.
pub const MESSAGE_HOLD: f64 = 1.4;
/// How long a requested hint stays highlighted.
pub const HINT_HOLD: f64 = 3.0;

/// One built-in puzzle in Lichess FEN + UCI format.
#[derive(Clone, Copy, Debug)]
pub struct Puzzle {
    pub title: &'static str,
    pub fen: &'static str,
    /// UCI moves; index 0 is the opponent's automatic first move.
    pub moves: &'static [&'static str],
}

/// Five built-in puzzles: four mates and one knight fork.
pub const PUZZLES: [Puzzle; 5] = [
    Puzzle {
        title: "Back-rank rook mate",
        fen: "7k/6pp/p7/8/8/8/5PPP/3R2K1 b - - 0 1",
        moves: &["a6a5", "d1d8"],
    },
    Puzzle {
        title: "Queen on the eighth rank",
        fen: "7k/6pp/p7/4Q3/8/8/5PPP/6K1 b - - 0 1",
        moves: &["a6a5", "e5b8"],
    },
    Puzzle {
        title: "Two-rook ladder",
        fen: "7k/R5pp/8/8/8/8/1R4PP/6K1 b - - 0 1",
        moves: &["g7g6", "b2b8"],
    },
    Puzzle {
        title: "Knight fork",
        fen: "4k3/8/1q6/8/8/2N5/8/4K3 b - - 0 1",
        moves: &["e8e7", "c3d5"],
    },
    Puzzle {
        title: "Knight and rook mate",
        fen: "7k/6pp/5N2/8/8/3B4/8/6KR b - - 0 1",
        moves: &["g7g6", "h1h7"],
    },
];

/// Current phase of a puzzle attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Waiting for the solver's move.
    YourTurn,
    /// Correct move played; waiting for the opponent's reply delay.
    AwaitingReply,
    /// A wrong move was played and will be taken back.
    WrongMove,
    /// All scripted solver moves have been played.
    Solved,
    /// The full solution was revealed.
    Solution,
}

/// How a candidate move was judged by [`PuzzleRunner::evaluate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The move matches the solution or delivers immediate checkmate.
    Correct { mate: bool },
    /// A legal move that neither matches nor mates; it will be taken back.
    Wrong,
    /// The move is illegal in the current position; let `Game` reject it.
    Illegal,
    /// Input is currently paused (reply pending, puzzle already solved, ...).
    Ignored,
}

/// Pure puzzle progress; the caller owns the `Game` and animation timing.
#[derive(Clone, Debug)]
pub struct PuzzleRunner {
    index: usize,
    /// Index in `puzzle.moves` of the next scripted move.
    cursor: usize,
    status: Status,
    message: &'static str,
    message_at: f64,
    hint: Option<Square>,
    hint_at: f64,
}

impl PuzzleRunner {
    /// Creates a runner for puzzle `index`, clamped to [`PUZZLES`].
    pub fn new(index: usize) -> Self {
        Self {
            index: index.min(PUZZLES.len() - 1),
            cursor: 0,
            status: Status::YourTurn,
            message: "",
            message_at: 0.0,
            hint: None,
            hint_at: 0.0,
        }
    }

    /// The active puzzle definition.
    pub fn puzzle(&self) -> &'static Puzzle {
        &PUZZLES[self.index]
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn count(&self) -> usize {
        PUZZLES.len()
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// True while history navigation is safe (puzzle finished or revealed).
    pub fn nav_enabled(&self) -> bool {
        matches!(self.status, Status::Solved | Status::Solution)
    }

    /// Colour of the side the player solves for: opposite the FEN's side to move.
    pub fn solver_color(&self) -> Color {
        self.puzzle()
            .fen
            .parse::<Fen>()
            .map_or(Color::White, |fen| !fen.into_setup().turn)
    }

    /// Loads the puzzle into `game` and plays the opponent's first move.
    pub fn start(&mut self, game: &mut Game, now: f64) -> Result<(), String> {
        *game = Game::from_fen(self.puzzle().fen)?;
        self.cursor = 0;
        self.status = Status::YourTurn;
        self.message = "";
        self.message_at = now;
        self.hint = None;
        self.hint_at = now;
        let first = self.puzzle().moves.first().copied().unwrap_or("");
        game.try_play_uci(first)?;
        self.cursor = 1;
        Ok(())
    }

    /// Status message to display at `now`, if a temporary message is active.
    pub fn message(&self, now: f64) -> &'static str {
        if self.message.is_empty() {
            return "";
        }
        if now - self.message_at < MESSAGE_HOLD || self.status == Status::WrongMove {
            self.message
        } else {
            ""
        }
    }

    /// True while the hint square should stay highlighted.
    pub fn hint_active(&self, now: f64) -> Option<Square> {
        (now - self.hint_at < HINT_HOLD)
            .then_some(self.hint)
            .flatten()
    }

    /// Highlights the source square of the expected next move.
    pub fn get_hint(&mut self, now: f64) -> Option<Square> {
        if self.status != Status::YourTurn {
            return None;
        }
        let uci: UciMove = self.expected_uci()?.parse().ok()?;
        let square = match uci {
            UciMove::Normal { from, .. } => Some(from),
            UciMove::Put { to, .. } => Some(to),
            UciMove::Null => None,
        }?;
        self.hint = Some(square);
        self.hint_at = now;
        Some(square)
    }

    /// Clears the hint highlight, e.g. after the player moves.
    pub fn clear_hint(&mut self) {
        self.hint = None;
    }

    /// Next scripted move, if any.
    pub fn expected_uci(&self) -> Option<&'static str> {
        self.puzzle().moves.get(self.cursor).copied()
    }

    /// The opponent's reply to play after a correct move, if the line continues.
    pub fn pending_reply(&self) -> Option<&'static str> {
        match self.status {
            Status::AwaitingReply => self.puzzle().moves.get(self.cursor + 1).copied(),
            _ => None,
        }
    }

    /// Judges a player's move against the expected solution and immediate mate.
    pub fn evaluate(
        &self,
        game: &Game,
        from: Square,
        to: Square,
        promotion: Option<Role>,
    ) -> Decision {
        if self.status != Status::YourTurn {
            return Decision::Ignored;
        }
        let probe = game.position().clone();
        let Ok(move_) = UciMove::Normal {
            from,
            to,
            promotion,
        }
        .to_move(&probe) else {
            return Decision::Illegal;
        };
        let mate = probe.play(move_).is_ok_and(|after| after.is_checkmate());
        if mate || UciMove::from_standard(move_).to_string() == self.expected_uci().unwrap_or("") {
            Decision::Correct { mate }
        } else {
            Decision::Wrong
        }
    }

    /// Records a correct move and the message/time it was played.
    pub fn accept_correct(&mut self, now: f64, mate: bool) {
        self.clear_hint();
        self.message = if mate { "Checkmate!" } else { "Correct!" };
        self.message_at = now;
        self.status = if mate || self.pending_reply_after_move().is_none() {
            Status::Solved
        } else {
            Status::AwaitingReply
        };
    }

    fn pending_reply_after_move(&self) -> Option<&'static str> {
        self.puzzle().moves.get(self.cursor + 1).copied()
    }

    /// Records a wrong move, which the caller will take back after a delay.
    pub fn reject_wrong(&mut self, now: f64) {
        self.clear_hint();
        self.status = Status::WrongMove;
        self.message = "Try again";
        self.message_at = now;
    }

    /// Returns to the solver's turn after the wrong move has been undone.
    pub fn take_back(&mut self, now: f64) {
        self.status = Status::YourTurn;
        self.message_at = now;
    }

    /// Plays the scripted opponent reply into `game` and advances the cursor.
    pub fn play_reply(&mut self, game: &mut Game) -> Result<(), String> {
        let Some(uci) = self.pending_reply() else {
            return Err("no reply pending".to_string());
        };
        game.try_play_uci(uci)?;
        self.cursor += 2;
        self.status = if self.expected_uci().is_some() {
            Status::YourTurn
        } else {
            Status::Solved
        };
        Ok(())
    }

    /// Plays every remaining scripted move into `game` to show the solution.
    pub fn show_solution(&mut self, game: &mut Game, now: f64) -> Result<(), String> {
        match self.status {
            Status::WrongMove => {
                game.go_end();
                game.truncate_last();
                self.status = Status::YourTurn;
            }
            Status::AwaitingReply => {
                if let Some(uci) = self.puzzle().moves.get(self.cursor + 1).copied() {
                    game.try_play_uci(uci)?;
                    self.cursor += 2;
                } else {
                    self.cursor += 1;
                }
                self.status = Status::YourTurn;
            }
            Status::Solved => {
                game.go_end();
                self.clear_hint();
                self.status = Status::Solution;
                self.message = "Solution";
                self.message_at = now;
                return Ok(());
            }
            // Already revealed: restore the solution position without replaying.
            Status::Solution => {
                game.go_end();
                return Ok(());
            }
            Status::YourTurn => {}
        }
        while let Some(uci) = self.expected_uci() {
            game.try_play_uci(uci)?;
            self.cursor += 1;
        }
        self.clear_hint();
        self.status = Status::Solution;
        self.message = "Solution";
        self.message_at = now;
        Ok(())
    }

    /// Returns a runner for the next puzzle in the built-in set.
    pub fn next(&self) -> Self {
        Self::new((self.index + 1) % PUZZLES.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_puzzle_move_is_legal() {
        for (index, puzzle) in PUZZLES.iter().enumerate() {
            let mut game = Game::from_fen(puzzle.fen)
                .unwrap_or_else(|error| panic!("puzzle {index} has an invalid FEN: {error}"));
            assert!(
                !game.is_game_over(),
                "puzzle {index} starts in an ended position"
            );
            for (ply, uci) in puzzle.moves.iter().enumerate() {
                game.try_play_uci(uci).unwrap_or_else(|error| {
                    panic!("puzzle {index} move {ply} ({uci}) is illegal: {error}")
                });
            }
            if index != 3 {
                assert!(
                    game.is_checkmate(),
                    "puzzle {index} solution should end in checkmate"
                );
            }
            let solver = !Fen::from_ascii(puzzle.fen.as_bytes())
                .expect("valid FEN")
                .into_setup()
                .turn;
            assert_eq!(
                PuzzleRunner::new(index).solver_color(),
                solver,
                "puzzle {index} solver orientation"
            );
        }
    }

    #[test]
    fn start_auto_plays_the_opponents_first_move() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        assert_eq!(game.ply(), 1);
        assert_eq!(game.mover_color(1), Some(Color::Black));
        assert_eq!(game.turn(), Color::White);
        assert_eq!(runner.status(), Status::YourTurn);
        assert_eq!(runner.expected_uci(), Some("d1d8"));
        assert_eq!(runner.solver_color(), Color::White);
    }

    #[test]
    fn correct_move_solves_a_single_move_puzzle() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        assert_eq!(
            runner.evaluate(&game, Square::D1, Square::D8, None),
            Decision::Correct { mate: true }
        );
        runner.accept_correct(1.1, true);
        assert_eq!(runner.status(), Status::Solved);
        assert_eq!(runner.message(1.5), "Checkmate!");
        assert_eq!(runner.message(4.0), "");
        assert_eq!(runner.pending_reply(), None);
    }

    #[test]
    fn wrong_move_is_rejected_and_taken_back() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        assert_eq!(
            runner.evaluate(&game, Square::D1, Square::D2, None),
            Decision::Wrong
        );
        runner.reject_wrong(1.0);
        game.try_play_uci("d1d2")
            .expect("wrong move is still legal");
        assert_eq!(runner.status(), Status::WrongMove);
        assert_eq!(runner.message(1.5), "Try again");
        game.go_back();
        runner.take_back(1.6);
        assert_eq!(runner.status(), Status::YourTurn);
        assert_eq!(game.ply(), 1);
    }

    #[test]
    fn any_immediate_checkmate_is_accepted() {
        let mut runner = PuzzleRunner::new(1);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        // e5e8# is a different mate from the scripted e5b8#.
        assert_eq!(
            runner.evaluate(&game, Square::E5, Square::E8, None),
            Decision::Correct { mate: true }
        );
    }

    #[test]
    fn hint_solution_and_next_puzzle_work() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        assert_eq!(runner.get_hint(1.0), Some(Square::D1));
        assert_eq!(runner.hint_active(1.5), Some(Square::D1));
        assert_eq!(runner.hint_active(5.0), None);
        runner
            .show_solution(&mut game, 2.0)
            .expect("solution plays");
        assert_eq!(runner.status(), Status::Solution);
        assert_eq!(runner.message(2.1), "Solution");
        assert!(game.is_checkmate());
        let mut next = runner.next();
        assert_eq!(next.index(), 1);
        next.start(&mut game, 3.0).expect("next puzzle starts");
        assert_eq!(game.ply(), 1);
        assert_eq!(next.status(), Status::YourTurn);
    }

    #[test]
    fn show_solution_recovers_from_a_wrong_move() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        runner.reject_wrong(1.0);
        game.try_play_uci("d1d2")
            .expect("wrong move is still legal");
        assert_eq!(runner.status(), Status::WrongMove);
        runner
            .show_solution(&mut game, 1.2)
            .expect("solution undoes the wrong move and replays");
        assert_eq!(runner.status(), Status::Solution);
        assert_eq!(game.ply(), 2);
        assert!(game.is_checkmate());
    }

    #[test]
    fn show_solution_after_solving_keeps_the_board() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        runner.accept_correct(1.1, true);
        game.try_play_uci("d1d8").expect("checkmate move");
        game.go_back();
        runner
            .show_solution(&mut game, 1.2)
            .expect("already solved puzzle can be revealed");
        assert_eq!(runner.status(), Status::Solution);
        assert_eq!(game.ply(), 2);
        assert!(game.is_checkmate());
        runner
            .show_solution(&mut game, 1.3)
            .expect("repeated reveal is harmless");
        assert_eq!(game.ply(), 2);
        assert!(game.is_checkmate());
    }

    #[test]
    fn repeated_solution_reveal_restores_the_solution_position() {
        let mut runner = PuzzleRunner::new(0);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        runner
            .show_solution(&mut game, 1.2)
            .expect("reveal solution");
        assert_eq!(game.ply(), 2);
        game.go_start();
        assert_eq!(game.ply(), 0);
        runner
            .show_solution(&mut game, 1.3)
            .expect("repeated reveal returns to the solution");
        assert_eq!(game.ply(), 2);
        assert!(game.is_checkmate());
    }

    #[test]
    fn repeated_solution_reveal_preserves_an_alternative_mate() {
        let mut runner = PuzzleRunner::new(1);
        let mut game = Game::new();
        runner.start(&mut game, 1.0).expect("puzzle starts");
        runner.accept_correct(1.1, true);
        game.try_play_uci("e5e8").expect("alternative checkmate");
        game.go_back();
        runner.show_solution(&mut game, 1.2).expect("reveal");
        runner.show_solution(&mut game, 1.3).expect("second reveal");
        assert_eq!(runner.status(), Status::Solution);
        assert_eq!(game.ply(), 2);
        assert_eq!(game.last_move().map(|m| m.to()), Some(Square::E8));
        assert!(game.is_checkmate());
    }
}
