//! Colors and board styling.

use macroquad::color::Color;
use macroquad::window::{screen_height, screen_width};

/// Official brand navy, used by the splash and title screens.
pub const NAVY: Color = Color::from_rgba(30, 27, 58, 255);
/// Black game surface and overlays.
pub const GAME_BG: Color = Color::from_rgba(0, 0, 0, 255);
/// Window background.
pub const BACKGROUND: Color = GAME_BG;
/// Deep navy behind the splash and title screens.
pub const SPLASH_BG: Color = NAVY;
/// Light board square (classic cream).
pub const BOARD_LIGHT: Color = Color::from_rgba(240, 217, 181, 255);
/// Dark board square (classic brown).
pub const BOARD_DARK: Color = Color::from_rgba(181, 136, 99, 255);
/// Highlight for the last move's origin and destination.
pub const SELECTION: Color = Color::from_rgba(255, 209, 82, 110);
/// Highlight for the currently selected square.
pub const SELECTED: Color = Color::from_rgba(255, 236, 150, 155);
/// Highlight for the square under the pointer.
pub const HOVER: Color = Color::from_rgba(255, 236, 150, 70);
/// Legal destination dots for the selected piece.
pub const LEGAL: Color = Color::from_rgba(255, 209, 82, 170);
/// Outline around the keyboard-focused square.
pub const FOCUS: Color = Color::from_rgba(255, 209, 82, 255);
/// Official coral, used only to reject an illegal move.
pub const REJECT: Color = Color::from_rgba(255, 90, 107, 255);
/// Coral pulse on the king that is currently in check.
pub const CHECK: Color = Color::from_rgba(255, 90, 107, 255);
/// Coordinates and secondary text.
pub const MUTED: Color = Color::from_rgba(188, 202, 191, 255);
/// Primary text.
pub const TEXT: Color = Color::from_rgba(245, 246, 238, 255);
/// Checkmate banner.
pub const BANNER: Color = Color::from_rgba(255, 209, 82, 255);

/// Text scale relative to the 900x760 design window. Clamped so a small
/// window stays legible and a very large one does not overflow.
pub fn text_scale() -> f32 {
    (screen_width() / 900.0)
        .min(screen_height() / 760.0)
        .clamp(0.8, 2.0)
}
