//! Images and drawing on them: `src/bitmap.cpp`.
//!
//! The original draws with pixman. The functions here give the same pixels,
//! including the ones that pixman leaves out because of its own limits.

use super::blend::{self, ALPHA};
use super::opacity::{ImageOpacity, Opacity};
use super::rect::Rect;

/// A color without premultiplied alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl Color {
    pub const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// The pixel for this color. Sic: the product is divided by 256, so that
    /// opaque white becomes 254 in all colors.
    fn pixel(self) -> u32 {
        let multiply = |color: u8| (color as u32 * self.alpha as u32) >> 8;
        (self.alpha as u32) << 24
            | multiply(self.red) << 16
            | multiply(self.green) << 8
            | multiply(self.blue)
    }
}

/// An image. Pixels are `0xAARRGGBB` with alpha multiplied into the colors.
///
/// Images that are not transparent count as opaque, whatever is in the unused
/// byte. The byte still takes part in all calculations like in the original.
#[derive(Clone)]
pub struct Bitmap {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    transparent: bool,
    image_opacity: ImageOpacity,
}

impl Bitmap {
    /// Limit for the memory of one image, 256 MiB. The original has none.
    const MAX_PIXELS: usize = 1 << 26;

    /// Creates an image with all pixels 0. `None` for sizes where the original
    /// stops with an error, and for images that are too large.
    pub fn new(width: i32, height: i32, transparent: bool) -> Option<Self> {
        let count = if width == 0 || height == 0 {
            0
        } else {
            usize::try_from(width)
                .ok()?
                .checked_mul(usize::try_from(height).ok()?)?
        };
        (count <= Self::MAX_PIXELS).then(|| Self {
            width,
            height,
            pixels: vec![0; count],
            transparent,
            image_opacity: ImageOpacity::Alpha8Bit,
        })
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Whether the image has an alpha channel.
    pub fn is_transparent(&self) -> bool {
        self.transparent
    }

    /// All rows from top to bottom without gaps.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    /// What [`Bitmap::detect_opacity`] has found, otherwise [`ImageOpacity::Alpha8Bit`].
    pub fn image_opacity(&self) -> ImageOpacity {
        self.image_opacity
    }

    /// Looks at all pixels to make later drawing of this image faster. Only for
    /// images that do not change any more (`Flag_ReadOnly`).
    pub fn detect_opacity(&mut self) {
        self.image_opacity = self.compute_opacity(&self.rect());
    }

    /// Looks at the pixels in the part of `rect` inside of the image.
    /// [`ImageOpacity::Transparent`] when there is none.
    pub fn compute_opacity(&self, rect: &Rect) -> ImageOpacity {
        if !self.transparent {
            return ImageOpacity::Opaque;
        }
        let mut found = Alphas::default();
        if let Some(area) = Area::new(self, rect) {
            for row in 0..area.height {
                found.add(&self.row(area.y + row)[area.x..area.x + area.width]);
                if found.partial {
                    break;
                }
            }
        }
        match found {
            Alphas { partial: true, .. } => ImageOpacity::Alpha8Bit,
            Alphas { visible: false, .. } => ImageOpacity::Transparent,
            Alphas { clear: false, .. } => ImageOpacity::Opaque,
            _ => ImageOpacity::Alpha1Bit,
        }
    }

    /// Sets all pixels to 0.
    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Sets the pixels in `rect` to 0.
    ///
    /// Where `rect` begins left of or above the image the original writes
    /// outside of its memory or into the end of the row above. That part is
    /// left out here.
    pub fn clear_rect(&mut self, rect: &Rect) {
        if let Some(area) = Area::new(self, rect) {
            area.clear(self);
        }
    }

    /// Sets all pixels to a color.
    pub fn fill(&mut self, color: Color) {
        self.pixels.fill(color.pixel());
    }

    /// Draws a color over the pixels in `rect`.
    pub fn fill_rect(&mut self, rect: &Rect, color: Color) {
        let color = color.pixel();
        let Some(area) = Area::new(self, rect) else {
            return;
        };
        if color == 0 || !area.fits_pixman(0, 0) {
            return;
        }
        for row in 0..area.height {
            let row = area.row_mut(self, row);
            if color >= ALPHA {
                row.fill(color);
            } else {
                blend::over_color(row, color);
            }
        }
    }

    /// Draws the part `src_rect` of an image at `x`, `y`.
    ///
    /// Parts of `src_rect` outside of `src` are transparent. For images without
    /// transparent pixels (see [`Bitmap::detect_opacity`]) that are drawn with
    /// full opacity they are set to 0 instead, like in [`Bitmap::blit_fast`].
    pub fn blit(&mut self, x: i32, y: i32, src: &Bitmap, src_rect: &Rect, opacity: Opacity) {
        if opacity.is_transparent() {
            return;
        }
        if opacity.is_opaque() && src.is_opaque() {
            return self.replace(x, y, src, src_rect);
        }
        let Some(mut area) = Area::new(self, &Rect { x, y, ..*src_rect }) else {
            return;
        };
        let Some(mask) = area.mask(src_rect, opacity) else {
            return;
        };
        if !area.fits_pixman(src_rect.x, src_rect.y) || src.is_too_large() {
            return;
        }
        area.width = mask.columns(&area);
        area.cut(src, src_rect);
        for row in 0..area.height {
            let from = area.source_row(src, src_rect, row);
            src.draw_row(
                area.row_mut(self, row),
                from,
                mask.opacity(area.skip_y + row),
            );
        }
    }

    /// Replaces the pixels at `x`, `y` with the part `src_rect` of an image.
    /// Parts of `src_rect` outside of `src` set the pixels to 0.
    ///
    /// Nothing happens for opacity 0, all other opacities are ignored.
    pub fn blit_fast(&mut self, x: i32, y: i32, src: &Bitmap, src_rect: &Rect, opacity: Opacity) {
        if !opacity.is_transparent() {
            self.replace(x, y, src, src_rect);
        }
    }

    /// Fills `dst_rect` with copies of the part `src_rect` of an image. `ox`, `oy`
    /// is the point of the pattern that is drawn at the corner of `dst_rect`.
    ///
    /// Parts of `src_rect` outside of `src` are transparent. The original stops
    /// or hangs when `src_rect` is empty, here nothing is drawn.
    pub fn tiled_blit(
        &mut self,
        (ox, oy): (i32, i32),
        src_rect: &Rect,
        src: &Bitmap,
        dst_rect: &Rect,
        opacity: Opacity,
    ) {
        // pixman refuses larger patterns
        let too_large = |size| size >= Bitmap::PIXMAN_MAX_SIZE;
        if opacity.is_transparent()
            || src_rect.is_empty()
            || too_large(src_rect.width)
            || too_large(src_rect.height)
        {
            return;
        }
        let ox = ox.rem_euclid(src_rect.width);
        let oy = oy.rem_euclid(src_rect.height);
        if src_rect.x < 0
            || src_rect.y < 0
            || src_rect.x > src.width - src_rect.width
            || src_rect.y > src.height - src_rect.height
        {
            if let Some(mut padded) = Bitmap::new(src_rect.width, src_rect.height, true) {
                padded.blit_fast(0, 0, src, src_rect, Opacity::OPAQUE);
                self.tiled_blit((ox, oy), &padded.rect(), &padded, dst_rect, opacity);
            }
            return;
        }
        if src_rect.x > 0 && !src.transparent {
            let pattern = src.misread_part(src_rect);
            return self.tiled_blit((ox, oy), &pattern.rect(), &pattern, dst_rect, opacity);
        }

        let Some(mut area) = Area::new(self, dst_rect) else {
            return;
        };
        let replace = opacity.is_opaque() && src.is_opaque();
        let Some(mask) = area.mask(src_rect, opacity) else {
            return;
        };
        if !area.fits_pixman(ox, oy) {
            return;
        }
        area.width = mask.columns(&area);
        // Sic: without alpha channel on both sides the unused byte is copied as
        // it is, except for patterns of a single pixel
        let single = src_rect.width == 1 && src_rect.height == 1;
        let set = if self.transparent || single {
            src.unused_alpha()
        } else {
            0
        };
        const WIDE: usize = 64;
        let mut wide = [0; WIDE];
        for row in 0..area.height {
            let y = (oy as usize + area.skip_y + row) % src_rect.height as usize;
            let from = &src.row(src_rect.y as usize + y)[src_rect.x as usize..];
            let mut from = &from[..src_rect.width as usize];
            // Pieces of a few pixels are slow to draw
            if from.len() <= WIDE / 2 && area.width > WIDE {
                let repeated = &mut wide[..WIDE / from.len() * from.len()];
                for copy in repeated.chunks_exact_mut(from.len()) {
                    copy.copy_from_slice(from);
                }
                from = repeated;
            }
            let opacity = mask.opacity(area.skip_y + row);
            let mut to = area.row_mut(self, row);
            let mut start = (ox as usize + area.skip_x) % from.len();
            while !to.is_empty() {
                let from = &from[start..];
                let count = from.len().min(to.len());
                let (part, rest) = to.split_at_mut(count);
                if replace {
                    blend::copy(part, &from[..count], set);
                } else {
                    src.draw_row(part, &from[..count], opacity);
                }
                to = rest;
                start = 0;
            }
        }
    }

    /// The part `rect` of an image without alpha channel, which begins at the
    /// wrong place: the original (`Bitmap::bpp`) skips 3 instead of 4 bytes for
    /// every pixel at the left of it.
    fn misread_part(&self, rect: &Rect) -> Bitmap {
        let (width, bytes) = (rect.width as usize, 3 * rect.x as usize);
        let mut pixels = Vec::with_capacity(width * rect.height as usize);
        for y in rect.y..rect.bottom() {
            let row = &self.row(y as usize)[bytes / 4..];
            pixels.extend((0..width).map(|x| {
                let next = row.get(x + 1).copied().unwrap_or(0);
                ((next as u64) << 32 | row[x] as u64).wrapping_shr(bytes as u32 % 4 * 8) as u32
            }));
        }
        Bitmap {
            width: rect.width,
            height: rect.height,
            pixels,
            ..*self
        }
    }

    /// Images from this width or height on cannot be drawn: pixman stops at
    /// numbers of 16 bits.
    const PIXMAN_MAX_SIZE: i32 = 0x7fff;

    fn is_too_large(&self) -> bool {
        self.width >= Self::PIXMAN_MAX_SIZE || self.height >= Self::PIXMAN_MAX_SIZE
    }

    /// Whether drawing with full opacity can overwrite the old pixels.
    fn is_opaque(&self) -> bool {
        !self.transparent || self.image_opacity == ImageOpacity::Opaque
    }

    /// What has to be set in every pixel so that alpha is right.
    fn unused_alpha(&self) -> u32 {
        if self.transparent { 0 } else { ALPHA }
    }

    fn row(&self, y: usize) -> &[u32] {
        let width = self.width as usize;
        &self.pixels[y * width..][..width]
    }

    /// Draws pixels of this image over a part of a row of another one.
    #[inline]
    fn draw_row(&self, to: &mut [u32], from: &[u32], opacity: u8) {
        match (opacity, self.transparent) {
            (0, _) => {}
            (255, true) => blend::over(to, from),
            _ => blend::over_with_opacity(to, from, self.unused_alpha(), opacity),
        }
    }

    fn replace(&mut self, x: i32, y: i32, src: &Bitmap, src_rect: &Rect) {
        let Some(area) = Area::new(self, &Rect { x, y, ..*src_rect }) else {
            return;
        };
        if !area.fits_pixman(src_rect.x, src_rect.y) || src.is_too_large() {
            return;
        }
        let mut inner = area;
        inner.cut(src, src_rect);
        let complete = inner == area;
        if !complete {
            area.clear(self);
        }
        // Sic: without alpha channel on both sides the unused byte is copied as it
        // is, unless a part is outside of the source
        let set = if self.transparent || !complete {
            src.unused_alpha()
        } else {
            0
        };
        for row in 0..inner.height {
            let from = inner.source_row(src, src_rect, row);
            blend::copy(inner.row_mut(self, row), from, set);
        }
    }
}

/// Which alpha values occur.
#[derive(Default)]
struct Alphas {
    /// A value above 0
    visible: bool,
    /// A value below 255
    clear: bool,
    /// A value between 0 and 255
    partial: bool,
}

impl Alphas {
    fn add(&mut self, pixels: &[u32]) {
        let (mut any, mut all, mut partial) = (0, u32::MAX, 0);
        for pixel in pixels {
            let alpha = pixel >> 24;
            any |= alpha;
            all &= pixel;
            // Only 0 and 255 become 0 or 1 modulo 256
            partial |= (alpha + 1) & 0xfe;
        }
        self.visible |= any != 0;
        self.clear |= all < ALPHA;
        self.partial |= partial != 0;
    }
}

/// The part of a drawing operation inside of the image that is drawn on.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Area {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    /// Number of columns and rows that were cut off at the left and at the top
    skip_x: usize,
    skip_y: usize,
}

impl Area {
    /// `None` when nothing of `rect` is inside of `dst`.
    fn new(dst: &Bitmap, rect: &Rect) -> Option<Self> {
        let (x, y) = (rect.x.max(0), rect.y.max(0));
        let width = rect.right().min(dst.width).checked_sub(x)?;
        let height = rect.bottom().min(dst.height).checked_sub(y)?;
        (width > 0 && height > 0).then_some(Self {
            x: x as usize,
            y: y as usize,
            width: width as usize,
            height: height as usize,
            skip_x: x.wrapping_sub(rect.x) as u32 as usize,
            skip_y: y.wrapping_sub(rect.y) as u32 as usize,
        })
    }

    /// pixman draws nothing at all when the part of the source, which begins at
    /// `x`, `y`, needs coordinates of more than 16 bits, with one pixel more at
    /// every side.
    fn fits_pixman(&self, x: i32, y: i32) -> bool {
        let fits = |start: i32, skip: usize, size: usize| {
            let start = start.wrapping_add(skip as i32) as i64;
            start > i16::MIN as i64 && start + (size as i64) < i16::MAX as i64
        };
        fits(x, self.skip_x, self.width) && fits(y, self.skip_y, self.height)
    }

    /// Removes the rows and columns that are outside of the source.
    fn cut(&mut self, src: &Bitmap, src_rect: &Rect) {
        let cut = |start: &mut usize, skip: &mut usize, size: &mut usize, from: i32, end: i32| {
            // The numbers are small after `fits_pixman`
            let first = from.wrapping_add(*skip as i32);
            let before = ((-first).max(0) as usize).min(*size);
            let after = (first + *size as i32 - end).max(0) as usize;
            *start += before;
            *skip += before;
            *size = (*size - before).saturating_sub(after);
        };
        cut(
            &mut self.x,
            &mut self.skip_x,
            &mut self.width,
            src_rect.x,
            src.width,
        );
        cut(
            &mut self.y,
            &mut self.skip_y,
            &mut self.height,
            src_rect.y,
            src.height,
        );
        if self.width == 0 {
            self.height = 0;
        }
    }

    /// The pixels of the source for a row of the area. Only after [`Area::cut`].
    fn source_row<'a>(&self, src: &'a Bitmap, src_rect: &Rect, row: usize) -> &'a [u32] {
        let x = src_rect.x.wrapping_add(self.skip_x as i32) as usize;
        let y = src_rect.y.wrapping_add((self.skip_y + row) as i32) as usize;
        &src.row(y)[x..x + self.width]
    }

    fn row_mut<'a>(&self, dst: &'a mut Bitmap, row: usize) -> &'a mut [u32] {
        let start = (self.y + row) * dst.width as usize + self.x;
        &mut dst.pixels[start..start + self.width]
    }

    fn clear(&self, dst: &mut Bitmap) {
        for row in 0..self.height {
            self.row_mut(dst, row).fill(0);
        }
    }

    /// `None` when pixman draws nothing with this opacity.
    fn mask(&self, src_rect: &Rect, opacity: Opacity) -> Option<Mask> {
        if opacity.is_opaque() {
            return Some(Mask::Uniform(255));
        }
        if !self.fits_pixman(0, 0) {
            return None;
        }
        if !opacity.is_split() {
            return Some(Mask::Uniform(opacity.top as u8));
        }
        Some(Mask::Split(SplitMask::new(src_rect, opacity)))
    }
}

/// Opacity for every row of a drawing operation.
enum Mask {
    Uniform(u8),
    Split(SplitMask),
}

impl Mask {
    /// `row` counts from the beginning of the operation, also when that is cut off.
    fn opacity(&self, row: usize) -> u8 {
        match self {
            Mask::Uniform(opacity) => *opacity,
            Mask::Split(mask) => match (mask.y(row as i32) - 1) >> 16 {
                0 => mask.top,
                1 => mask.bottom,
                _ => 0,
            },
        }
    }

    /// Number of columns of the area that are drawn.
    fn columns(&self, area: &Area) -> usize {
        match self {
            Mask::Uniform(_) => area.width,
            Mask::Split(mask) => {
                let inside = |column: &usize| (mask.x(*column as i32) - 1) >> 16 == 0;
                (area.skip_x..area.skip_x + area.width)
                    .take_while(inside)
                    .count()
            }
        }
    }
}

/// The original stretches an image of one column and two rows over the source
/// and moves it by the split. All numbers have 16 bits after the binary point.
/// Their rounding decides which row has which opacity for tall images. pixman has
/// a limit for them too, but no pixel is visible where it is reached.
struct SplitMask {
    top: u8,
    bottom: u8,
    scale_x: i32,
    scale_y: i32,
    offset_y: i32,
}

impl SplitMask {
    fn new(src_rect: &Rect, opacity: Opacity) -> Self {
        let fixed = |size: i32| (1.0 / size as f64 * 65536.0) as i32;
        let scale_y = fixed(src_rect.height);
        Self {
            // Sic: only the lowest byte counts
            top: opacity.top as u8,
            bottom: opacity.bottom as u8,
            scale_x: fixed(src_rect.width),
            scale_y,
            // Sic: only 16 bits of the split count, large ones become negative
            offset_y: scale_y * opacity.split as i16 as i32,
        }
    }

    /// Position in the small image for the center of a column.
    fn x(&self, column: i32) -> i64 {
        Self::scale(self.scale_x, column)
    }

    /// Position in the small image for the center of a row.
    fn y(&self, row: i32) -> i64 {
        Self::scale(self.scale_y, row) + self.offset_y as i64
    }

    fn scale(scale: i32, position: i32) -> i64 {
        let scale = scale as i64;
        scale * position as i64 + ((scale * 0x8000 + 0x8000) >> 16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::rand::Rand;

    fn filled(width: i32, height: i32, transparent: bool, pixel: u32) -> Bitmap {
        let mut bitmap = Bitmap::new(width, height, transparent).unwrap();
        bitmap.pixels_mut().fill(pixel);
        bitmap
    }

    #[test]
    fn white_is_filled_with_254() {
        let mut bitmap = filled(2, 1, true, 0);
        bitmap.fill(Color::new(255, 255, 255, 255));
        assert_eq!(bitmap.pixels(), [0xfffe_fefe; 2]);
    }

    #[test]
    fn blit_blends_and_cuts() {
        // 17 columns are two blocks and one more pixel
        let mut dst = filled(17, 2, true, 0xff00_64c8);
        let src = filled(40, 1, true, 0x8040_2010);
        dst.blit(-3, 1, &src, &src.rect(), Opacity::OPAQUE);
        assert_eq!(dst.pixels()[..17], [0xff00_64c8; 17]);
        assert_eq!(dst.pixels()[17..], [0xff40_5274; 17]);

        let mut dst = filled(3, 1, true, 0xff00_0000);
        dst.blit(2, 0, &src, &Rect::new(-1, 0, 5, 1), Opacity::OPAQUE);
        assert_eq!(dst.pixels(), [0xff00_0000; 3]);
    }

    #[test]
    fn opaque_images_replace_the_target_with_0_outside_of_the_source() {
        let mut dst = filled(4, 1, true, 0xff11_1111);
        let src = filled(1, 1, false, 0x0022_2222);
        dst.blit(0, 0, &src, &Rect::new(-1, 0, 3, 1), Opacity::OPAQUE);
        assert_eq!(dst.pixels(), [0, 0xff22_2222, 0, 0xff11_1111]);
    }

    #[test]
    fn split_counts_from_the_bottom() {
        let mut dst = filled(1, 4, true, 0);
        let src = filled(1, 4, true, 0xffff_ffff);
        dst.blit(0, 0, &src, &src.rect(), Opacity::split(255, 0, 1));
        assert_eq!(dst.pixels(), [u32::MAX, u32::MAX, u32::MAX, 0]);
    }

    #[test]
    fn opacity_is_detected() {
        let mut bitmap = filled(9, 9, true, 0);
        assert_eq!(
            bitmap.compute_opacity(&bitmap.rect()),
            ImageOpacity::Transparent
        );
        bitmap.pixels_mut()[80] = ALPHA;
        assert_eq!(
            bitmap.compute_opacity(&bitmap.rect()),
            ImageOpacity::Alpha1Bit
        );
        let corner = Rect::new(8, 8, 5, 5);
        assert_eq!(bitmap.compute_opacity(&corner), ImageOpacity::Opaque);
        bitmap.pixels_mut()[0] = 1 << 24;
        assert_eq!(
            bitmap.compute_opacity(&bitmap.rect()),
            ImageOpacity::Alpha8Bit
        );
    }

    #[test]
    fn sizes_are_limited() {
        assert!(Bitmap::new(-1, 1, true).is_none());
        assert!(Bitmap::new(i32::MAX, i32::MAX, true).is_none());
        assert!(Bitmap::new(0, i32::MAX, true).is_some());
    }

    /// Includes the values that the comparison with the original has to leave out.
    #[test]
    fn extreme_values_are_safe() {
        const VALUES: [i32; 20] = [
            i32::MIN,
            i32::MIN + 1,
            -1 << 30,
            -65536,
            -32768,
            -32767,
            -9,
            -1,
            0,
            1,
            2,
            5,
            8,
            255,
            32766,
            32767,
            65536,
            1 << 30,
            i32::MAX - 1,
            i32::MAX,
        ];
        let mut rand = Rand::default();
        for (width, height) in [(0, 0), (0, 5), (1, 1), (9, 3), (33, 17)] {
            for transparent in [false, true] {
                let mut dst = filled(20, 10, transparent, 0x8040_2010);
                let src = filled(width, height, !transparent, 0x8040_2010);
                for _ in 0..2_000 {
                    let mut value = || VALUES[rand.number(0, VALUES.len() as i32 - 1) as usize];
                    let mut rect = || Rect::new(value(), value(), value(), value());
                    let (a, b) = (rect(), rect());
                    let opacity = Opacity::split(value(), value(), value());
                    let (x, y) = (value(), value());
                    dst.blit(x, y, &src, &a, opacity);
                    dst.blit_fast(x, y, &src, &a, opacity);
                    // Not with large patterns, which take long without optimization
                    if a.width < 256 && a.height < 256 {
                        dst.tiled_blit((x, y), &a, &src, &b, opacity);
                    }
                    dst.clear_rect(&a);
                    dst.fill_rect(&a, Color::new(9, 99, 200, x as u8));
                    dst.compute_opacity(&a);
                }
            }
        }
    }
}
