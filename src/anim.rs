//! Small fixed-capacity tween queue. No per-frame heap allocations.

use macroquad::math::Vec2;
use shakmaty::{Piece, Square};

/// Piece slide length in seconds (milestone 3 target: 200-300 ms).
pub const MOVE_DURATION: f32 = 0.26;
/// Length of the checkmate screen shake.
pub const SHAKE_DURATION: f32 = 0.36;
/// Length of the checked king's highlight pulse.
pub const CHECK_DURATION: f32 = 0.9;
/// Time the splash is shown before it hands over to the title menu.
pub const SPLASH_DURATION: f32 = 2.0;
/// One full wiggle loop of the splash mascot.
pub const SPLASH_WIGGLE_PERIOD: f32 = 1.8;
/// Mascot rotation amplitude, in degrees, to either side of upright.
pub const SPLASH_WIGGLE_DEGREES: f32 = 3.0;
/// Length of the fade from splash to title, and from title to the game.
pub const SCREEN_FADE: f32 = 0.35;
/// Length of the board turn that hands the game to the other side.
pub const BOARD_TURN_DURATION: f32 = 0.48;

const MAX_MOVES: usize = 8;

/// Cubic ease-out: quick start, gentle landing.
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Smooth sine ease: accelerates and decelerates symmetrically.
pub fn ease_in_out_sine(t: f32) -> f32 {
    0.5 - 0.5 * (std::f32::consts::PI * t.clamp(0.0, 1.0)).cos()
}

/// Splash timeline. All values are pure functions of `now`, so the frame loop
/// owns no animation state and draws only while the splash is on screen.
#[derive(Clone, Copy)]
pub struct SplashTween {
    born: f64,
}

impl SplashTween {
    /// Starts a splash timeline at `now`.
    pub fn new(now: f64) -> Self {
        Self { born: now }
    }

    /// Seconds since the splash appeared.
    pub fn elapsed(&self, now: f64) -> f32 {
        (now - self.born) as f32
    }

    /// True once the splash has been on screen for `SPLASH_DURATION` seconds.
    pub fn finished(&self, now: f64) -> bool {
        self.elapsed(now) >= SPLASH_DURATION
    }

    /// Mascot tilt in radians: ±`SPLASH_WIGGLE_DEGREES` on a 1.8 s loop.
    pub fn wiggle_radians(&self, now: f64) -> f32 {
        let phase = self.elapsed(now) / SPLASH_WIGGLE_PERIOD;
        SPLASH_WIGGLE_DEGREES.to_radians() * (phase * std::f32::consts::TAU).sin()
    }

    /// 0..1 pulse for the coral shake lines, twice per wiggle loop.
    pub fn shake_pulse(&self, now: f64) -> f32 {
        let half = SPLASH_WIGGLE_PERIOD * 0.5;
        let phase = (self.elapsed(now) % half) / half;
        let ping_pong = if phase < 0.5 {
            phase * 2.0
        } else {
            (1.0 - phase) * 2.0
        };
        ease_in_out_sine(ping_pong)
    }

    /// 0..1 fade-in of the wordmark underneath the mascot.
    pub fn wordmark_alpha(&self, now: f64) -> f32 {
        ease_out_cubic((self.elapsed(now) - 0.25) / 0.85)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_finishes_after_its_duration() {
        let tween = SplashTween::new(10.0);
        assert!(!tween.finished(11.9));
        assert!(tween.finished(12.0));
    }

    #[test]
    fn wiggle_stays_within_three_degrees_and_loops() {
        let tween = SplashTween::new(0.0);
        let limit = SPLASH_WIGGLE_DEGREES.to_radians();
        for step in 0..=180 {
            let now = step as f64 * SPLASH_WIGGLE_PERIOD as f64 / 180.0;
            assert!(tween.wiggle_radians(now) <= limit + f32::EPSILON);
            assert!(tween.wiggle_radians(now) >= -limit - f32::EPSILON);
        }
        assert!(tween.wiggle_radians(0.0).abs() < 1e-6);
        assert!(tween.wiggle_radians(SPLASH_WIGGLE_PERIOD as f64).abs() < 1e-4);
    }

    #[test]
    fn pulses_and_wordmark_fade_stay_normalized() {
        let tween = SplashTween::new(0.0);
        for step in 0..=200 {
            let now = step as f64 * SPLASH_DURATION as f64 / 200.0;
            assert!((0.0..=1.0).contains(&tween.shake_pulse(now)));
            assert!((0.0..=1.0).contains(&tween.wordmark_alpha(now)));
        }
        assert!(tween.wordmark_alpha(0.0) < 0.01);
        assert!(tween.wordmark_alpha(SPLASH_DURATION as f64) > 0.99);
    }

    #[test]
    fn check_pulse_is_bounded_and_drives_frames() {
        let mut animations = Animations::new();
        assert!(!animations.busy(1.0));
        assert_eq!(animations.check_pulse(1.0), None);

        animations.check(1.0);
        assert!(animations.busy(1.0));
        for step in 0..90 {
            let now = 1.0 + step as f64 * CHECK_DURATION as f64 / 90.0;
            assert_eq!(
                animations
                    .check_pulse(now)
                    .map(|pulse| (0.0..=1.0).contains(&pulse)),
                Some(true),
                "pulse outside 0..1 at step {step}"
            );
        }
        animations.update(1.0 + CHECK_DURATION as f64);
        assert!(!animations.busy(2.0));
        assert_eq!(animations.check_pulse(2.0), None);
    }

    #[test]
    fn board_turn_progress_always_goes_from_zero_to_one() {
        let mut animations = Animations::new();
        assert_eq!(animations.turn_progress(5.0), None);

        animations.turn(5.0);
        assert!(animations.board_turning(5.0));
        assert_eq!(animations.turn_progress(5.0), Some(0.0));

        let mut previous = 0.0;
        for step in 1..=20 {
            let now = 5.0 + step as f64 * BOARD_TURN_DURATION as f64 / 20.0;
            let progress = animations.turn_progress(now).expect("turn in flight");
            assert!((0.0..=1.0).contains(&progress));
            assert!(progress >= previous, "turn progress went backwards");
            previous = progress;
        }
        assert!((previous - 1.0).abs() < 1e-6);

        animations.update(5.0 + BOARD_TURN_DURATION as f64);
        assert!(!animations.board_turning(5.0 + BOARD_TURN_DURATION as f64));
        assert_eq!(
            animations.turn_progress(5.0 + BOARD_TURN_DURATION as f64),
            None
        );
    }
}

/// One in-flight move animation.
#[derive(Clone, Copy)]
pub struct MoveAnimation {
    piece: Piece,
    from: Vec2,
    to: Vec2,
    to_square: Square,
    captured: Option<Piece>,
    captured_square: Option<Square>,
    captured_center: Option<Vec2>,
    born: f64,
}

impl MoveAnimation {
    /// Creates a slide from `from` to `to`.
    ///
    /// `capture` bundles the captured piece, its square and its screen center.
    pub fn new(
        piece: Piece,
        from: Vec2,
        to: Vec2,
        to_square: Square,
        capture: Option<(Piece, Square, Vec2)>,
        now: f64,
    ) -> Self {
        let (captured, captured_square, captured_center) = match capture {
            Some((piece, square, center)) => (Some(piece), Some(square), Some(center)),
            None => (None, None, None),
        };
        Self {
            piece,
            from,
            to,
            to_square,
            captured,
            captured_square,
            captured_center,
            born: now,
        }
    }

    /// Returns true once the slide has finished.
    pub fn finished(&self, now: f64) -> bool {
        now - self.born >= MOVE_DURATION as f64
    }

    /// Returns true if a static piece on `square` must be hidden while animating.
    pub fn covers(&self, square: Square) -> bool {
        self.to_square == square || self.captured_square == Some(square)
    }

    /// Interpolated piece position for this frame.
    pub fn position(&self, now: f64) -> Vec2 {
        let elapsed = ((now - self.born) / MOVE_DURATION as f64) as f32;
        self.from.lerp(self.to, ease_out_cubic(elapsed))
    }

    /// Piece being moved.
    pub fn piece(&self) -> Piece {
        self.piece
    }

    /// Captured piece and its opacity for this frame, if any.
    pub fn captured_frame(&self, now: f64) -> Option<(Piece, Vec2, f32)> {
        let center = self.captured_center?;
        let piece = self.captured?;
        let elapsed = ((now - self.born) / MOVE_DURATION as f64) as f32;
        Some((piece, center, 1.0 - ease_out_cubic(elapsed)))
    }
}

/// Animation state: a small move queue, a board turn and optional effects.
pub struct Animations {
    moves: [Option<MoveAnimation>; MAX_MOVES],
    shake_start: Option<f64>,
    check_start: Option<f64>,
    turn_start: Option<f64>,
}

impl Default for Animations {
    fn default() -> Self {
        Self::new()
    }
}

impl Animations {
    /// Creates empty animation state.
    pub fn new() -> Self {
        Self {
            moves: [None; MAX_MOVES],
            shake_start: None,
            check_start: None,
            turn_start: None,
        }
    }

    /// Drops all animations, e.g. when the game is reset.
    pub fn clear(&mut self) {
        self.moves = [None; MAX_MOVES];
        self.shake_start = None;
        self.check_start = None;
        self.turn_start = None;
    }

    /// Queues a move slide if a slot is free.
    pub fn push(&mut self, animation: MoveAnimation) {
        if let Some(slot) = self.moves.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(animation);
        }
    }

    /// Starts a checkmate shake.
    pub fn shake(&mut self, now: f64) {
        self.shake_start = Some(now);
    }

    /// Starts the checked king's highlight pulse.
    pub fn check(&mut self, now: f64) {
        self.check_start = Some(now);
    }

    /// Starts a 180° board turn from the current side to the other side.
    pub fn turn(&mut self, now: f64) {
        self.turn_start = Some(now);
    }

    /// True while the board is turning.
    pub fn board_turning(&self, now: f64) -> bool {
        self.turn_start
            .is_some_and(|start| now - start < BOARD_TURN_DURATION as f64)
    }

    /// Progress of the turn in `0..1`, from the starting orientation to its
    /// opposite. Always increases, regardless of which side is turning.
    /// `None` when no turn is in flight.
    pub fn turn_progress(&self, now: f64) -> Option<f32> {
        let start = self.turn_start?;
        let elapsed = ((now - start) / BOARD_TURN_DURATION as f64) as f32;
        Some(ease_in_out_sine(elapsed.clamp(0.0, 1.0)))
    }

    /// Opacity envelope of the check pulse, or `None` when it has ended.
    pub fn check_pulse(&self, now: f64) -> Option<f32> {
        let start = self.check_start?;
        let elapsed = ((now - start) / CHECK_DURATION as f64) as f32;
        if !(0.0..1.0).contains(&elapsed) {
            return None;
        }
        let beat = (elapsed * std::f32::consts::TAU * 2.0).sin().abs();
        Some(ease_in_out_sine(beat) * (1.0 - elapsed))
    }

    /// Retires finished animations.
    pub fn update(&mut self, now: f64) {
        for slot in &mut self.moves {
            if slot.is_some_and(|animation| animation.finished(now)) {
                *slot = None;
            }
        }
        if self
            .shake_start
            .is_some_and(|start| now - start >= SHAKE_DURATION as f64)
        {
            self.shake_start = None;
        }
        if self
            .check_start
            .is_some_and(|start| now - start >= CHECK_DURATION as f64)
        {
            self.check_start = None;
        }
        if self
            .turn_start
            .is_some_and(|start| now - start >= BOARD_TURN_DURATION as f64)
        {
            self.turn_start = None;
        }
    }

    /// True while at least one piece is still sliding.
    pub fn moves_busy(&self, now: f64) -> bool {
        self.moves().any(|animation| !animation.finished(now))
    }

    /// Reports whether the event loop must keep drawing frames.
    pub fn busy(&self, now: f64) -> bool {
        self.moves_busy(now)
            || self.shake_start.is_some()
            || self.check_start.is_some()
            || self.turn_start.is_some()
    }

    /// Iterates over live move animations.
    pub fn moves(&self) -> impl Iterator<Item = &MoveAnimation> {
        self.moves.iter().flatten()
    }

    /// Reports whether a static piece on `square` is currently animated.
    pub fn covers(&self, square: Square) -> bool {
        self.moves().any(|animation| animation.covers(square))
    }

    /// Screen-space shake offset for this frame.
    pub fn shake_offset(&self, now: f64) -> Vec2 {
        let Some(start) = self.shake_start else {
            return Vec2::ZERO;
        };
        let t = ((now - start) / SHAKE_DURATION as f64).clamp(0.0, 1.0) as f32;
        let decay = (1.0 - t).powi(2);
        let phase = t * std::f32::consts::TAU * 3.0;
        Vec2::new(phase.sin() * 9.0 * decay, phase.cos() * 5.0 * decay)
    }

    /// Banner opacity, or `None` when no shake is active.
    pub fn banner_alpha(&self, now: f64) -> Option<f32> {
        let start = self.shake_start?;
        let t = ((now - start) / SHAKE_DURATION as f64) as f32;
        Some(if t < 0.15 {
            (t / 0.15).clamp(0.0, 1.0)
        } else {
            ((1.0 - t) / 0.85).clamp(0.0, 1.0)
        })
    }
}
