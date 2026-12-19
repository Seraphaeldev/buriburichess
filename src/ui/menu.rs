//! Minimal in-window status display, including the checkmate banner.

use macroquad::color::Color;
use macroquad::text::{draw_text, measure_text};
use macroquad::window::{screen_height, screen_width};
use shakmaty::Color as PieceColor;

use crate::anim::Animations;
use crate::game::Game;
use crate::ui::theme;

const TITLE_SIZE: f32 = 22.0;
const BANNER_SIZE: f32 = 52.0;

/// Draws the turn indicator and the checkmate banner.
pub fn draw(game: &Game, animations: &Animations, now: f64) {
    let width = screen_width();
    let height = screen_height();
    let scale = theme::text_scale();
    let title_size = TITLE_SIZE * scale;
    let banner_size = BANNER_SIZE * scale;

    let status: &'static str = if game.is_game_over() {
        "Game over - press R to restart"
    } else {
        match game.turn() {
            PieceColor::White => "White to move",
            PieceColor::Black => "Black to move",
        }
    };

    draw_text(status, 24.0 * scale, 26.0 * scale, title_size, theme::TEXT);
    // The banner fades in with the shake and stays visible after it ends.
    if game.is_checkmate() {
        let alpha = animations.banner_alpha(now).unwrap_or(1.0);
        let size = banner_size + 6.0 * scale * (1.0 - alpha);
        let color = Color {
            a: theme::BANNER.a * alpha,
            ..theme::BANNER
        };
        let banner = "BURI BURI!";
        let banner_width = measure_text(banner, None, size as u16, 1.0).width;
        draw_text(
            banner,
            (width - banner_width) * 0.5,
            height * 0.5,
            size,
            color,
        );
    }
}
