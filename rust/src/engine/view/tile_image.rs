//! An image with tiles in columns and rows: the chipset, or what `autotile` has made.

use std::rc::Rc;

use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;
use crate::gfx::opacity::{ImageOpacity, Opacity};
use crate::gfx::rect::Rect;

/// Size of a tile in pixels
const SIZE: i32 = Bitmap::TILE_SIZE;
/// More than a chipset has
const COLUMNS: usize = 32;

pub struct TileImage {
    image: Rc<Bitmap>,
    /// The tiles with the tone of the screen, at the same places. Each is made when it is
    /// drawn for the first time.
    tinted: Option<Bitmap>,
    /// By the number of the tile
    is_tinted: Vec<bool>,
}

/// How the tiles of one part of a layer are drawn
#[derive(Clone, Copy)]
pub struct Look {
    pub tone: Tone,
    /// Nothing is behind the tiles: they are copied with their transparent pixels.
    pub is_copied: bool,
}

impl TileImage {
    /// The numbers of [`TileImage::draw_at`] are lower. A replaced tile can be one of 256, more
    /// than a chipset has; the last one is in row 34.
    pub const PLACES: usize = COLUMNS * 35;

    pub fn new(image: Rc<Bitmap>) -> Self {
        Self {
            image,
            tinted: None,
            is_tinted: Vec::new(),
        }
    }

    pub fn image(&self) -> &Rc<Bitmap> {
        &self.image
    }

    /// The tone of the screen is another one now.
    pub fn forget_tinted(&mut self) {
        self.is_tinted.fill(false);
        // Without partly transparent pixels the new tile replaces everything of the old one
        if self.image.image_opacity() == ImageOpacity::Alpha8Bit
            && let Some(tinted) = &mut self.tinted
        {
            tinted.clear();
        }
    }

    /// Draws the tile in a column and row of the image at `x`, `y`. `number` is only for the
    /// list of tiles that are tinted. Sic: a tile with several numbers is tinted once for each,
    /// which can be seen if it is partly transparent.
    pub fn draw(
        &mut self,
        dst: &mut Bitmap,
        (x, y): (i32, i32),
        (column, row): (i32, i32),
        number: usize,
        look: Look,
    ) {
        let opacity = self.image.tile_opacity(column, row);
        if opacity == ImageOpacity::Transparent {
            return;
        }
        let rect = Rect::new(column * SIZE, row * SIZE, SIZE, SIZE);
        if look.tone != Tone::NEUTRAL {
            self.tint(&rect, number, look.tone);
        }
        let image = match &self.tinted {
            Some(tinted) if look.tone != Tone::NEUTRAL => tinted,
            _ => &*self.image,
        };
        if opacity == ImageOpacity::Opaque || look.is_copied {
            dst.blit_fast(x, y, image, &rect, Opacity::OPAQUE);
        } else {
            dst.blit(x, y, image, &rect, Opacity::OPAQUE);
        }
    }

    /// [`TileImage::draw`] for a tile that has only one number
    pub fn draw_at(&mut self, dst: &mut Bitmap, at: (i32, i32), place: (i32, i32), look: Look) {
        let number = place.1 as usize * COLUMNS + place.0 as usize;
        self.draw(dst, at, place, number, look);
    }

    fn tint(&mut self, rect: &Rect, number: usize, tone: Tone) {
        if number >= self.is_tinted.len() {
            self.is_tinted.resize(number + 1, false);
        }
        if std::mem::replace(&mut self.is_tinted[number], true) {
            return;
        }
        if self.tinted.is_none() {
            self.tinted = Bitmap::new(self.image.width(), self.image.height(), true);
        }
        if let Some(tinted) = &mut self.tinted {
            let image = &self.image;
            tinted.tone_blit(rect.x, rect.y, image, rect, tone, Opacity::OPAQUE);
        }
    }
}
