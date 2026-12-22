//! Analysis move list and navigation help, drawn beside the board.

use std::fmt::{self, Write as _};

use macroquad::shapes::{draw_rectangle, draw_rectangle_lines};
use macroquad::text::draw_text;

use crate::game::Game;
use crate::ui::board::{BoardLayout, analysis_sidebar_width};
use crate::ui::theme;

/// Small stack-backed string so the per-frame move list does not allocate.
struct StackText {
    bytes: [u8; 96],
    len: usize,
}

impl StackText {
    fn new() -> Self {
        Self {
            bytes: [0; 96],
            len: 0,
        }
    }

    fn push(&mut self, ch: char) {
        let mut buffer = [0; 4];
        let _ = self.write_str(ch.encode_utf8(&mut buffer));
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

impl fmt::Write for StackText {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let space = self.bytes.len() - self.len;
        let count = text.len().min(space);
        self.bytes[self.len..self.len + count].copy_from_slice(&text.as_bytes()[..count]);
        self.len += count;
        Ok(())
    }
}

/// Draws the always-visible move list beside the board, with the current ply
/// highlighted. `arrows_navigate` reflects whether Left/Right step history.
pub fn draw(game: &Game, layout: &BoardLayout, arrows_navigate: bool) {
    let scale = theme::text_scale();
    let width = analysis_sidebar_width();
    let x = layout.origin().x + layout.square() * 8.0 + 14.0 * scale;
    let y = layout.origin().y;
    let height = layout.square() * 8.0;

    draw_rectangle(x, y, width, height, theme::GAME_BG);
    draw_rectangle_lines(x, y, width, height, 1.0, theme::MUTED);

    let title_size = 17.0 * scale;
    draw_text(
        "Move list",
        x + 12.0 * scale,
        y + 24.0 * scale,
        title_size,
        theme::TEXT,
    );
    let step_help = if arrows_navigate {
        "Left/Right or ,/. step"
    } else {
        ",/. step"
    };
    draw_text(
        step_help,
        x + 12.0 * scale,
        y + 44.0 * scale,
        10.5 * scale,
        theme::MUTED,
    );
    draw_text(
        "Home/End jump",
        x + 12.0 * scale,
        y + 58.0 * scale,
        10.5 * scale,
        theme::MUTED,
    );

    let row_height = 21.0 * scale;
    let text_size = 14.0 * scale;
    let list_top = y + 78.0 * scale;
    let max_rows = ((height - 88.0 * scale) / row_height).max(1.0) as usize;
    let row_count = (game.ply_count() - 1).div_ceil(2);
    let skipped = row_count.saturating_sub(max_rows);

    for row in skipped..row_count {
        let first_ply = row * 2 + 1;
        let second_ply = first_ply + 1;
        let row_y = list_top + (row - skipped) as f32 * row_height;
        if game.ply() == first_ply || game.ply() == second_ply {
            draw_rectangle(
                x + 4.0 * scale,
                row_y - row_height + 3.0 * scale,
                width - 8.0 * scale,
                row_height,
                theme::SELECTION,
            );
        }

        let mut label = StackText::new();
        let _ = write!(label, "{}. ", first_ply.div_ceil(2));
        if let Some(san) = game.san(first_ply) {
            let _ = write!(label, "{san}");
        }
        label.push(' ');
        if let Some(san) = game.san(second_ply) {
            let _ = write!(label, "{san}");
        }
        draw_text(
            label.as_str(),
            x + 12.0 * scale,
            row_y,
            text_size,
            theme::TEXT,
        );
    }

    if game.ply() == 0 {
        draw_text(
            "Start position",
            x + 12.0 * scale,
            list_top,
            text_size,
            theme::MUTED,
        );
    }
}
