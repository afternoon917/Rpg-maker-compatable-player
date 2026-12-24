//! Drawing through a mask, mostly glyphs: `MaskedBlit` of `src/bitmap.cpp`.

use super::area::Area;
use super::bitmap::Bitmap;
use super::blend;
use super::color::Color;
use super::rect::Rect;

/// An opacity for every pixel: 0 draws nothing, 255 everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlphaMask {
    width: i32,
    height: i32,
    alpha: Vec<u8>,
}

impl AlphaMask {
    /// A mask with 0 everywhere. A negative size counts as 0.
    pub fn new(width: i32, height: i32) -> Self {
        let (width, height) = (width.max(0), height.max(0));
        Self {
            width,
            height,
            alpha: vec![0; width as usize * height as usize],
        }
    }

    /// The alpha channel of an image.
    pub fn from_bitmap(bitmap: &Bitmap) -> Self {
        let set = bitmap.unused_alpha();
        let pixels = bitmap.pixels().iter();
        Self {
            alpha: pixels.map(|pixel| ((pixel | set) >> 24) as u8).collect(),
            ..Self::new(bitmap.width(), bitmap.height())
        }
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    /// All rows from top to bottom without gaps.
    pub fn alpha(&self) -> &[u8] {
        &self.alpha
    }

    pub fn alpha_mut(&mut self) -> &mut [u8] {
        &mut self.alpha
    }

    /// The part of `dst_rect` that can be drawn, when `pos` is the point at its corner.
    fn area(&self, dst: &Bitmap, dst_rect: &Rect, pos: (i32, i32)) -> Option<Area> {
        let mut area = Area::new(dst, dst_rect)?;
        let is_too_large = self.width.max(self.height) >= Bitmap::PIXMAN_MAX_SIZE;
        if is_too_large || !area.fits_pixman(pos.0, pos.1) {
            return None;
        }
        area.cut(pos, (self.width, self.height));
        Some(area)
    }

    fn row(&self, area: &Area, pos: (i32, i32), row: usize) -> &[u8] {
        let (x, y) = area.source_point(pos, row);
        &self.alpha[y * self.width as usize + x..][..area.width]
    }
}

impl Bitmap {
    /// Draws an image, beginning at the point `src_pos` in it, over the pixels in `dst_rect`
    /// where the mask is. `mask_pos` is the point in the mask at the corner of `dst_rect`.
    pub fn masked_blit(
        &mut self,
        dst_rect: &Rect,
        mask: &AlphaMask,
        mask_pos: (i32, i32),
        src: &Bitmap,
        src_pos: (i32, i32),
    ) {
        let fits =
            Area::new(self, dst_rect).is_some_and(|area| area.fits_pixman(src_pos.0, src_pos.1));
        if !fits || src.is_too_large() {
            return;
        }
        let Some(mut area) = mask.area(self, dst_rect, mask_pos) else {
            return;
        };
        area.cut(src_pos, (src.width(), src.height()));
        let is_opaque = !src.is_transparent();
        let masks = (0..area.height).map(|row| mask.row(&area, mask_pos, row));
        for ((to, from), mask) in area.rows(self, src, src_pos).zip(masks) {
            blend::over_with_mask(to, from, is_opaque, mask);
        }
    }

    /// Draws a color over the pixels in `dst_rect` where the mask is.
    ///
    /// Sic: the color is not multiplied by its alpha, so with a small alpha it is too bright.
    pub fn masked_fill(
        &mut self,
        dst_rect: &Rect,
        mask: &AlphaMask,
        mask_pos: (i32, i32),
        color: Color,
    ) {
        let fits = Area::new(self, dst_rect).is_some_and(|area| area.fits_pixman(0, 0));
        let Some(area) = mask.area(self, dst_rect, mask_pos).filter(|_| fits) else {
            return;
        };
        let color = [color.to_argb(); 64];
        for row in 0..area.height {
            let alpha = mask.row(&area, mask_pos, row).chunks(color.len());
            let to = area.row_mut(self, row).chunks_mut(color.len());
            for (to, alpha) in to.zip(alpha) {
                blend::over_with_mask(to, &color[..alpha.len()], false, alpha);
            }
        }
    }
}
