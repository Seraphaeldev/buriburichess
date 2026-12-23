//! Embedded UI font, loaded once at startup from a subset of IBM Plex Sans
//! (SIL Open Font License 1.1, see `fonts/OFL.txt`).
//!
//! All in-window text goes through these helpers so the subset font is used
//! consistently without reloading or re-parsing it inside the frame loop.

use std::sync::OnceLock;

use macroquad::color::Color;
use macroquad::text::{Font, TextParams, draw_text_ex, load_ttf_font_from_bytes, measure_text};

const FONT_BYTES: &[u8] = include_bytes!("fonts/IBMPlexSans-Regular-subset.ttf");

static UI_FONT: OnceLock<Font> = OnceLock::new();

/// Decodes the embedded subset font once, before the first frame.
pub fn load() -> Result<(), macroquad::Error> {
    let font = load_ttf_font_from_bytes(FONT_BYTES)?;
    let _ = UI_FONT.set(font);
    Ok(())
}

/// The loaded font, or `None` before startup loading.
pub fn font() -> Option<&'static Font> {
    UI_FONT.get()
}

/// Draws `text` with the embedded font, falling back to macroquad's default.
pub fn draw(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text_ex(
        text,
        x,
        y,
        TextParams {
            font: font(),
            font_size: size as u16,
            color,
            ..Default::default()
        },
    );
}

/// Width of `text` with the embedded font at `size`.
pub fn measure(text: &str, size: f32) -> f32 {
    measure_text(text, font(), size as u16, 1.0).width
}
