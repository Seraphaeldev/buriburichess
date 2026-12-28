//! Small fixed-capacity tween queue. No per-frame heap allocations.

use macroquad::math::Vec2;
use shakmaty::{Piece, Square};

/// Piece slide length in seconds (milestone 3 target: 200-300 ms).
pub const MOVE_DURATION: f32 = 0.26;
/// Length of the checkmate screen shake.
pub const SHAKE_DURATION: f32 = 0.36;
/// Length of the checked king's highlight pulse.
pub const CHECK_DURATION: f32 = 0.9;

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

/// Animation state: a small move queue and optional effects.
pub struct Animations {
    moves: [Option<MoveAnimation>; MAX_MOVES],
    shake_start: Option<f64>,
    check_start: Option<f64>,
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
        }
    }

    /// Drops all animations, e.g. when the game is reset.
    pub fn clear(&mut self) {
        self.moves = [None; MAX_MOVES];
        self.shake_start = None;
        self.check_start = None;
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

    /// Retires in-flight slides ending on or capturing `squares`.
    ///
    /// A fast follow-up move can reuse a square before the previous slide
    /// finishes; dropping the stale slide prevents drawing the same piece
    /// twice (as both a slide and a capture fade, or two slides).
    pub fn retire_slides_on(&mut self, squares: &[Square]) {
        for slot in &mut self.moves {
            if slot.is_some_and(|animation| squares.iter().any(|square| animation.covers(*square)))
            {
                *slot = None;
            }
        }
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
    }

    /// True while at least one piece is still sliding.
    pub fn moves_busy(&self, now: f64) -> bool {
        self.moves().any(|animation| !animation.finished(now))
    }

    /// Reports whether the event loop must keep drawing frames.
    pub fn busy(&self, now: f64) -> bool {
        self.moves_busy(now) || self.shake_start.is_some() || self.check_start.is_some()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retiring_slides_on_squares_keeps_unrelated_slides() {
        use macroquad::math::Vec2;
        use shakmaty::Color;

        let mut animations = Animations::new();
        let piece = Piece {
            color: Color::White,
            role: shakmaty::Role::Pawn,
        };
        animations.push(MoveAnimation::new(
            piece,
            Vec2::ZERO,
            Vec2::splat(10.0),
            Square::D5,
            Some((piece, Square::D5, Vec2::splat(10.0))),
            1.0,
        ));
        animations.push(MoveAnimation::new(
            piece,
            Vec2::ZERO,
            Vec2::splat(20.0),
            Square::E4,
            None,
            1.0,
        ));

        // A capture on d5 must drop the still-sliding pawn (and its fade).
        animations.retire_slides_on(&[Square::D5]);
        let remaining: Vec<_> = animations.moves().collect();
        assert_eq!(remaining.len(), 1);
        assert!(animations.covers(Square::E4));
        assert!(!animations.covers(Square::D5));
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
}
