//! Per-piece sprite assets, baked into the binary and decoded once at startup.

use macroquad::Error;
use macroquad::texture::{FilterMode, Image, Texture2D};
use shakmaty::{Color as PieceColor, Piece, Role};

macro_rules! sprite {
    ($path:literal) => {
        include_bytes!($path)
    };
}

const WHITE_SPRITES: [&[u8]; 6] = [
    sprite!("../../assets/pieces/white/pawn.png"),
    sprite!("../../assets/pieces/white/knight.png"),
    sprite!("../../assets/pieces/white/bishop.png"),
    sprite!("../../assets/pieces/white/rook.png"),
    sprite!("../../assets/pieces/white/queen.png"),
    sprite!("../../assets/pieces/white/king.png"),
];

const BLACK_SPRITES: [&[u8]; 6] = [
    sprite!("../../assets/pieces/black/pawn.png"),
    sprite!("../../assets/pieces/black/knight.png"),
    sprite!("../../assets/pieces/black/bishop.png"),
    sprite!("../../assets/pieces/black/rook.png"),
    sprite!("../../assets/pieces/black/queen.png"),
    sprite!("../../assets/pieces/black/king.png"),
];

/// Twelve preloaded piece textures: six roles for each color.
pub struct PieceSprites {
    white: [Texture2D; 6],
    black: [Texture2D; 6],
}

impl PieceSprites {
    /// Decodes every bundled PNG into a GPU texture. Called once, before the
    /// first frame; no asset I/O happens inside the frame loop.
    pub fn load() -> Result<Self, Error> {
        Ok(Self {
            white: load_set(WHITE_SPRITES)?,
            black: load_set(BLACK_SPRITES)?,
        })
    }

    /// Returns the sprite for `piece`.
    pub fn get(&self, piece: Piece) -> &Texture2D {
        let index = role_index(piece.role);
        if piece.color == PieceColor::White {
            &self.white[index]
        } else {
            &self.black[index]
        }
    }
}

fn load_set(files: [&[u8]; 6]) -> Result<[Texture2D; 6], Error> {
    Ok([
        load_one(files[0])?,
        load_one(files[1])?,
        load_one(files[2])?,
        load_one(files[3])?,
        load_one(files[4])?,
        load_one(files[5])?,
    ])
}

fn load_one(bytes: &[u8]) -> Result<Texture2D, Error> {
    let image = Image::from_file_with_format(bytes, None)?;
    let texture = Texture2D::from_image(&image);
    texture.set_filter(FilterMode::Linear);
    Ok(texture)
}

fn role_index(role: Role) -> usize {
    match role {
        Role::Pawn => 0,
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::King => 5,
    }
}
