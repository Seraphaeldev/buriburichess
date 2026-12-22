//! Colors and board styling.

use macroquad::color::Color;
use macroquad::window::{screen_height, screen_width};

/// Official brand navy, used by the splash and title screens.
pub const NAVY: Color = Color::from_rgba(30, 27, 58, 255);
/// Dark grey game surface behind the board and panel.
pub const GAME_BG: Color = Color::from_rgba(38, 37, 34, 255);
/// Window background.
pub const BACKGROUND: Color = GAME_BG;
/// Deep navy behind the splash and title screens.
pub const SPLASH_BG: Color = NAVY;
/// Light board square (Lichess default cream).
pub const BOARD_LIGHT: Color = Color::from_rgba(240, 217, 181, 255);
/// Dark board square (Lichess default brown).
pub const BOARD_DARK: Color = Color::from_rgba(181, 136, 99, 255);
/// Panel and card surface, one tone above the background.
pub const PANEL: Color = Color::from_rgba(48, 46, 43, 255);
/// Alternating move-list row shade.
pub const PANEL_ALT: Color = Color::from_rgba(56, 54, 50, 255);
/// Highlight for the current move-list row.
pub const PANEL_ACTIVE: Color = Color::from_rgba(92, 82, 60, 255);
/// Prompt card and button surface.
pub const CARD: Color = Color::from_rgba(62, 60, 56, 255);
/// Subtle divider and outline color.
pub const BORDER: Color = Color::from_rgba(82, 79, 74, 255);
/// Highlight for the last move's origin and destination.
pub const SELECTION: Color = Color::from_rgba(255, 209, 82, 110);
/// Highlight for the currently selected square.
pub const SELECTED: Color = Color::from_rgba(255, 236, 150, 155);
/// Highlight for the square under the pointer.
pub const HOVER: Color = Color::from_rgba(255, 236, 150, 70);
/// Legal destination dots for the selected piece.
pub const LEGAL: Color = Color::from_rgba(255, 209, 82, 170);
/// Outline around the keyboard-focused square and puzzle hints.
pub const FOCUS: Color = Color::from_rgba(255, 209, 82, 255);
/// Official coral, used to reject an illegal move and show puzzle retries.
pub const REJECT: Color = Color::from_rgba(255, 90, 107, 255);
/// Coral pulse on the king that is currently in check.
pub const CHECK: Color = Color::from_rgba(255, 90, 107, 255);
/// Green success accent for solved puzzles.
pub const SUCCESS: Color = Color::from_rgba(155, 209, 127, 255);
/// Coordinates and secondary text.
pub const MUTED: Color = Color::from_rgba(168, 166, 160, 255);
/// Primary text.
pub const TEXT: Color = Color::from_rgba(237, 237, 234, 255);
/// Checkmate banner.
pub const BANNER: Color = Color::from_rgba(255, 209, 82, 255);

/// Text scale relative to the 900x760 design window. Clamped so a small
/// window stays legible and a very large one does not overflow.
pub fn text_scale() -> f32 {
    (screen_width() / 900.0)
        .min(screen_height() / 760.0)
        .clamp(0.8, 2.0)
}
