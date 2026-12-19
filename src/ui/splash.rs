//! Splash screen and title menu, drawn from the logo assets that are decoded
//! once at startup. Nothing here loads a file or allocates during a frame.

use macroquad::Error;
use macroquad::color::{Color, WHITE};
use macroquad::input::{MouseButton, get_last_key_pressed, is_mouse_button_pressed};
use macroquad::math::Vec2;
use macroquad::text::{draw_text, measure_text};
use macroquad::texture::{DrawTextureParams, Image, Texture2D, draw_texture_ex};
use macroquad::window::{screen_height, screen_width};

use crate::anim::{SplashTween, ease_in_out_sine};
use crate::ui::theme;

const MASCOT_BYTES: &[u8] = include_bytes!("../../assets/splash/pawn-mascot.png");
const SHAKE_BYTES: &[u8] = include_bytes!("../../assets/splash/shake-lines.png");
const WORDMARK_BYTES: &[u8] = include_bytes!("../../assets/splash/wordmark.png");

const PROMPT: &str = "Click or press any key to play";
const PROMPT_SIZE: f32 = 22.0;
/// The official mark's base bottom sits at y=180 of its 200x200 canvas.
const MARK_BASE_FRACTION: f32 = 180.0 / 200.0;
/// Aspect of the wordmark cropped from the official full logo.
const WORDMARK_ASPECT: f32 = 71.0 / 519.0;

/// The three logo textures used by the splash and title screens.
pub struct SplashAssets {
    mascot: Texture2D,
    shakes: Texture2D,
    wordmark: Texture2D,
}

impl SplashAssets {
    /// Decodes each bundled PNG into a GPU texture. Called once at startup.
    pub fn load() -> Result<Self, Error> {
        Ok(Self {
            mascot: decode(MASCOT_BYTES)?,
            shakes: decode(SHAKE_BYTES)?,
            wordmark: decode(WORDMARK_BYTES)?,
        })
    }
}

fn decode(bytes: &[u8]) -> Result<Texture2D, Error> {
    let image = Image::from_file_with_format(bytes, None)?;
    Ok(Texture2D::from_image(&image))
}

/// True when any key was pressed or any mouse button clicked this frame.
pub fn any_input() -> bool {
    get_last_key_pressed().is_some()
        || [MouseButton::Left, MouseButton::Middle, MouseButton::Right]
            .iter()
            .any(|button| is_mouse_button_pressed(*button))
}

/// Draws the wiggling mascot, pulsing coral shake lines and fading wordmark.
///
/// `alpha` is the screen's overall opacity, used for the fade to the title.
pub fn draw_splash(assets: &SplashAssets, tween: &SplashTween, now: f64, alpha: f32) {
    let width = screen_width();
    let height = screen_height();
    let size = width.min(height) * 0.34;
    let center_x = width * 0.5;
    let base_y = height * 0.5 + size * 0.30;

    // Both halves of the official mark share one 200x200 canvas, so drawing
    // them at the same rect keeps the coral lines exactly beside the head.
    let mark_x = center_x - size * 0.5;
    let mark_y = base_y - size;
    let pulse = tween.shake_pulse(now);
    draw_texture_ex(
        &assets.shakes,
        mark_x,
        mark_y,
        with_alpha(WHITE, alpha * (0.35 + 0.65 * pulse)),
        DrawTextureParams {
            dest_size: Some(Vec2::splat(size)),
            ..Default::default()
        },
    );

    // Rotate around the artwork's base, not the texture's transparent edge.
    let pivot_y = base_y - size * (1.0 - MARK_BASE_FRACTION);
    draw_texture_ex(
        &assets.mascot,
        mark_x,
        mark_y,
        with_alpha(WHITE, alpha),
        DrawTextureParams {
            dest_size: Some(Vec2::splat(size)),
            rotation: tween.wiggle_radians(now),
            pivot: Some(Vec2::new(center_x, pivot_y)),
            ..Default::default()
        },
    );

    let wordmark_width = width * 0.62;
    let wordmark_height = wordmark_width * WORDMARK_ASPECT;
    draw_texture_ex(
        &assets.wordmark,
        center_x - wordmark_width * 0.5,
        base_y + size * 0.05,
        with_alpha(WHITE, alpha * tween.wordmark_alpha(now)),
        DrawTextureParams {
            dest_size: Some(Vec2::new(wordmark_width, wordmark_height)),
            ..Default::default()
        },
    );
}

/// Draws the minimal title menu the splash fades into.
pub fn draw_title(assets: &SplashAssets, now: f64, alpha: f32) {
    let width = screen_width();
    let height = screen_height();
    let center_x = width * 0.5;

    let wordmark_width = width * 0.66;
    let wordmark_height = wordmark_width * WORDMARK_ASPECT;
    let wordmark_y = height * 0.34;
    draw_texture_ex(
        &assets.wordmark,
        center_x - wordmark_width * 0.5,
        wordmark_y,
        with_alpha(WHITE, alpha),
        DrawTextureParams {
            dest_size: Some(Vec2::new(wordmark_width, wordmark_height)),
            ..Default::default()
        },
    );

    // Gently pulse the prompt so the idle menu still animates.
    let phase = (now as f32 % 2.0) * 0.5;
    let ping_pong = if phase < 0.5 {
        phase * 2.0
    } else {
        (1.0 - phase) * 2.0
    };
    let prompt_alpha = alpha * (0.45 + 0.55 * ease_in_out_sine(ping_pong));
    let prompt_size = PROMPT_SIZE * theme::text_scale();
    let prompt_width = measure_text(PROMPT, None, prompt_size as u16, 1.0).width;
    draw_text(
        PROMPT,
        center_x - prompt_width * 0.5,
        wordmark_y + wordmark_height + 64.0 * theme::text_scale(),
        prompt_size,
        with_alpha(theme::TEXT, prompt_alpha),
    );
}

fn with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}
