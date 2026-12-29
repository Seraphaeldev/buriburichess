//! Window icon supplied to the OS from the generated brand artwork.

use macroquad::miniquad::conf::Icon;

const SMALL_LEN: usize = 16 * 16 * 4;
const MEDIUM_LEN: usize = 32 * 32 * 4;
const BIG_LEN: usize = 64 * 64 * 4;
const TOTAL_LEN: usize = SMALL_LEN + MEDIUM_LEN + BIG_LEN;

/// 16x16, 32x32 and 64x64 RGBA bitmaps, concatenated in that order.
const RGBA: &[u8] = include_bytes!("../../assets/branding/window-icon.rgba");

/// Returns the buriburichess window icon, or miniquad's fallback if the
/// embedded bitmaps have an unexpected size.
pub fn window_icon() -> Icon {
    if RGBA.len() != TOTAL_LEN {
        return Icon::miniquad_logo();
    }
    let mut small = [0u8; SMALL_LEN];
    let mut medium = [0u8; MEDIUM_LEN];
    let mut big = [0u8; BIG_LEN];
    small.copy_from_slice(&RGBA[..SMALL_LEN]);
    medium.copy_from_slice(&RGBA[SMALL_LEN..SMALL_LEN + MEDIUM_LEN]);
    big.copy_from_slice(&RGBA[SMALL_LEN + MEDIUM_LEN..]);
    Icon { small, medium, big }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_window_icon_has_all_three_bitmaps() {
        assert_eq!(RGBA.len(), TOTAL_LEN);
        assert_eq!(window_icon().small.len(), SMALL_LEN);
        assert_eq!(window_icon().medium.len(), MEDIUM_LEN);
        assert_eq!(window_icon().big.len(), BIG_LEN);
    }
}
