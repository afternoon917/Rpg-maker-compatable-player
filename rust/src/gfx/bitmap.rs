//! Images and drawing on them: `src/bitmap.cpp`.
//!
//! The original draws with pixman. The functions here give the same pixels,
//! including the ones that pixman leaves out because of its own limits.

use crate::engine::output;

use super::area::{Area, Mask};
use super::blend::{self, ALPHA};
use super::color::Color;
use super::image::{self, Image};
use super::opacity::{ImageOpacity, Opacity};
use super::rect::Rect;
use std::cell::Cell;
use std::ops::{Deref, DerefMut};

/// Limit of this port for the pixels of all images together, 512 MiB: a game can show as many as
/// it likes. The original ends when there is no memory left.
const MAX_PIXELS: usize = 1 << 27;

/// Images up to this size may be twice as many: windows and the screen need them.
const SMALL: usize = 1 << 17;

thread_local! {
    static PIXELS: Cell<usize> = const { Cell::new(0) };
}

/// The pixels of an image, which count for [`MAX_PIXELS`] as long as they are there
struct Pixels(Vec<u32>);

impl Pixels {
    fn new(pixels: Vec<u32>) -> Self {
        PIXELS.set(PIXELS.get() + pixels.len());
        Self(pixels)
    }

    /// Whether there is room for so many more
    fn has_room(count: usize) -> bool {
        let limit = if count <= SMALL {
            2 * MAX_PIXELS
        } else {
            MAX_PIXELS
        };
        PIXELS.get() + count <= limit
    }
}

impl Clone for Pixels {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
    }
}

impl Drop for Pixels {
    fn drop(&mut self) {
        PIXELS.set(PIXELS.get().saturating_sub(self.0.len()));
    }
}

impl Deref for Pixels {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        &self.0
    }
}

impl DerefMut for Pixels {
    fn deref_mut(&mut self) -> &mut [u32] {
        &mut self.0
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
    pixels: Pixels,
    transparent: bool,
    image_opacity: ImageOpacity,
    /// Opacity of the tiles of a chipset, [`Bitmap::TILE_SIZE`] pixels wide and high
    tile_opacity: Vec<ImageOpacity>,
    background_color: Color,
    shadow_color: Color,
    id: String,
    original_bpp: i32,
}

/// What an image is used for (`Bitmap::Flags`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Flags {
    /// A system graphic: has a background and a shadow color
    pub system: bool,
    /// A chipset: has an opacity for every tile
    pub chipset: bool,
    /// Keeps the colors of transparent pixels in the background of windows
    pub keep_system_background: bool,
    /// Does not change any more, which makes drawing it faster
    pub read_only: bool,
}

impl Bitmap {
    pub const TILE_SIZE: i32 = 16;

    /// Creates an image with all pixels 0. `None` for sizes where the original
    /// stops with an error, for images that are too large, and if there are too many.
    pub fn new(width: i32, height: i32, transparent: bool) -> Option<Self> {
        let count = if width == 0 || height == 0 {
            0
        } else {
            image::pixel_count(width, height).filter(|count| Pixels::has_room(*count))?
        };
        let pixels = vec![0; count];
        Some(Self::with_pixels(width, height, pixels, transparent))
    }

    /// An image that the engine cannot do without, however many a game shows. The size is known to be
    /// good.
    pub fn needed(width: i32, height: i32, transparent: bool) -> Self {
        let count = image::pixel_count(width, height).expect("the size is valid");
        Self::with_pixels(width, height, vec![0; count], transparent)
    }

    /// Without checks, for sizes that are known to be good.
    fn with_pixels(width: i32, height: i32, pixels: Vec<u32>, transparent: bool) -> Self {
        Self {
            width,
            height,
            pixels: Pixels::new(pixels),
            transparent,
            image_opacity: ImageOpacity::Alpha8Bit,
            tile_opacity: Vec::new(),
            background_color: Color::default(),
            shadow_color: Color::default(),
            id: String::new(),
            original_bpp: 0,
        }
    }

    /// Creates an image that is filled with a color.
    pub fn with_color(width: i32, height: i32, color: Color) -> Option<Self> {
        let mut bitmap = Self::new(width, height, true)?;
        bitmap.fill(color);
        Some(bitmap)
    }

    /// Creates an image from the part `src_rect` of another one.
    pub fn from_part(src: &Bitmap, src_rect: &Rect, transparent: bool) -> Option<Self> {
        let mut bitmap = Self::new(src_rect.width, src_rect.height, transparent)?;
        bitmap.blit(0, 0, src, src_rect, Opacity::OPAQUE);
        Some(bitmap)
    }

    /// Creates an image from the bytes of a PNG, BMP or XYZ file. `None` if it is damaged or
    /// something else, with a warning. `name` is for that and becomes the ID.
    ///
    /// Without `transparent` all pixels are opaque, else those of the first color of the
    /// palette are transparent.
    pub fn from_file(bytes: &[u8], name: &str, transparent: bool, flags: Flags) -> Option<Self> {
        let image = Image::read(bytes, name, transparent)
            .map_err(|message| output::warning(format_args!("{message}")))
            .ok()?;
        let mut pixels = image.pixels;
        if pixels.is_empty() {
            return None;
        }
        if !Pixels::has_room(pixels.len()) {
            output::warning(format_args!("Too many images: {name}"));
            return None;
        }
        for (y, row) in pixels.chunks_exact_mut(image.width as usize).enumerate() {
            let keep = if flags.keep_system_background && y < 32 {
                32
            } else {
                0
            };
            for pixel in row.iter_mut().skip(keep) {
                *pixel = multiply_alpha(*pixel);
            }
        }
        if !transparent {
            pixels.iter_mut().for_each(|pixel| *pixel |= ALPHA);
        }
        let mut bitmap = Self::with_pixels(image.width, image.height, pixels, transparent);
        if bitmap.is_too_large() {
            // The original draws the image from the file on an empty one
            bitmap.pixels.fill(0);
        }
        bitmap.check_pixels(flags);
        bitmap.original_bpp = image.bits_per_pixel;
        bitmap.id = name.to_owned();
        Some(bitmap)
    }

    /// Collects what the flags ask for. Only for images that do not change any more.
    pub fn check_pixels(&mut self, flags: Flags) {
        if flags.system {
            let color = |x, y| match self.rect().is_out_of_bounds(&Rect::new(x, y, 1, 1)) {
                true => Color::default(),
                false => Color::from_argb(self.row(y as usize)[x as usize] | self.unused_alpha()),
            };
            (self.background_color, self.shadow_color) = (color(0, 32), color(16, 32));
        }
        if flags.chipset {
            let (columns, rows) = (self.width / Self::TILE_SIZE, self.height / Self::TILE_SIZE);
            self.tile_opacity = (0..rows * columns)
                .map(|i| {
                    let (x, y) = (i % columns * Self::TILE_SIZE, i / columns * Self::TILE_SIZE);
                    self.compute_opacity(&Rect::new(x, y, Self::TILE_SIZE, Self::TILE_SIZE))
                })
                .collect();
        }
        if flags.read_only {
            self.detect_opacity();
        }
    }

    /// A name that is different for images with different contents, or empty.
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn set_id(&mut self, id: String) {
        self.id = id;
    }

    /// Bits per pixel in the file: 4 or 8 for a palette and for gray, else 24 or 32.
    pub fn original_bpp(&self) -> i32 {
        self.original_bpp
    }

    /// The color behind everything, from a system graphic.
    pub fn background_color(&self) -> Color {
        self.background_color
    }

    /// The color of the shadow of texts, from a system graphic.
    pub fn shadow_color(&self) -> Color {
        self.shadow_color
    }

    /// What is known about a tile of a chipset, counted in tiles.
    pub fn tile_opacity(&self, x: i32, y: i32) -> ImageOpacity {
        let columns = self.width / Self::TILE_SIZE;
        if !(0..columns).contains(&x) || y < 0 {
            return ImageOpacity::Alpha8Bit;
        }
        let index = y as usize * columns as usize + x as usize;
        let opacity = self.tile_opacity.get(index).copied();
        opacity.unwrap_or(ImageOpacity::Alpha8Bit)
    }

    /// The color of a pixel as it is stored, with alpha multiplied into it.
    pub fn color_at(&self, x: i32, y: i32) -> Color {
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return Color::default();
        }
        // Sic: 3 bytes per pixel without alpha channel, see `part_of_memory`
        let part = self.part_of_memory(&Rect::new(x, y, 1, 1));
        part.map_or(Color::default(), |part| Color::from_argb(part.pixels[0]))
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
        let pos = (src_rect.x, src_rect.y);
        let mask = Mask::new(src_rect, opacity, None);
        if !area.fits_pixman(pos.0, pos.1) || src.is_too_large() || !mask.fits_pixman(&area, (0, 0))
        {
            return;
        }
        area.cut(pos, (src.width, src.height));
        let rows = area.rows(self, src, pos);
        if let Mask::Uniform(opacity) = mask {
            return rows.for_each(|(to, from)| src.draw_row(to, from, opacity));
        }
        for (row, (to, from)) in rows.enumerate() {
            let (x, y) = (area.skip_x as i32, (area.skip_y + row) as i32);
            for (columns, opacity) in mask.parts(x, y, area.width) {
                src.draw_row(&mut to[columns.clone()], &from[columns], opacity);
            }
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

    /// Like [`Bitmap::blit`], but what goes over the right or the lower edge comes in again at
    /// the other side.
    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    pub fn edge_mirror_blit(
        &mut self,
        x: i32,
        y: i32,
        src: &Bitmap,
        src_rect: &Rect,
        mirror_x: bool,
        mirror_y: bool,
        opacity: Opacity,
    ) {
        let mirror_x = mirror_x && x.wrapping_add(src_rect.width) > self.width;
        let mirror_y = mirror_y && y.wrapping_add(src_rect.height) > self.height;
        let (left, top) = (x.wrapping_sub(self.width), y.wrapping_sub(self.height));
        self.blit(x, y, src, src_rect, opacity);
        if mirror_x {
            self.blit(left, y, src, src_rect, opacity);
        }
        if mirror_y {
            self.blit(x, top, src, src_rect, opacity);
        }
        if mirror_x && mirror_y {
            self.blit(left, top, src, src_rect, opacity);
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
            if let Some(pattern) = src.part_of_memory(src_rect) {
                self.tiled_blit((ox, oy), &pattern.rect(), &pattern, dst_rect, opacity);
            }
            return;
        }

        let Some(area) = Area::new(self, dst_rect) else {
            return;
        };
        let replace = opacity.is_opaque() && src.is_opaque();
        let mask = Mask::new(src_rect, opacity, None);
        if !area.fits_pixman(ox, oy) || !mask.fits_pixman(&area, (0, 0)) {
            return;
        }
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
            let (x, y) = (area.skip_x as i32, (area.skip_y + row) as i32);
            for (columns, opacity) in mask.parts(x, y, area.width) {
                let mut start = (ox as usize + area.skip_x + columns.start) % from.len();
                let mut to = &mut area.row_mut(self, row)[columns];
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
    }

    /// The memory that the original takes for the part `rect` of an image (`GetSubimage`). Sic:
    /// without alpha channel it skips 3 instead of 4 bytes for every pixel at the left of
    /// `rect`. Behind the end of a row the next one follows. What is outside of the memory is 0
    /// here. `None` for sizes that are not possible.
    pub(super) fn part_of_memory(&self, rect: &Rect) -> Option<Bitmap> {
        let mut part = Bitmap::new(rect.width, rect.height, self.transparent)?;
        if part.pixels.is_empty() {
            return Some(part);
        }
        let skipped = rect.x as i64 * if self.transparent { 4 } else { 3 };
        let pixel = |index: i64| {
            let pixel = usize::try_from(index).ok().and_then(|i| self.pixels.get(i));
            pixel.copied().unwrap_or(0) as u64
        };
        let shift = skipped.rem_euclid(4) * 8;
        let rows = part.pixels.chunks_exact_mut(rect.width as usize);
        for (y, row) in (rect.y as i64..).zip(rows) {
            let first = y * self.width as i64 + skipped.div_euclid(4);
            for (index, to) in (first..).zip(row) {
                *to = ((pixel(index + 1) << 32 | pixel(index)) >> shift) as u32;
            }
        }
        Some(part)
    }

    /// Images from this width or height on cannot be drawn: pixman stops at
    /// numbers of 16 bits.
    pub(super) const PIXMAN_MAX_SIZE: i32 = 0x7fff;

    pub(super) fn is_too_large(&self) -> bool {
        self.width >= Self::PIXMAN_MAX_SIZE || self.height >= Self::PIXMAN_MAX_SIZE
    }

    /// Whether drawing with full opacity can overwrite the old pixels.
    pub(super) fn is_opaque(&self) -> bool {
        !self.transparent || self.image_opacity == ImageOpacity::Opaque
    }

    /// What has to be set in every pixel so that alpha is right.
    pub(super) fn unused_alpha(&self) -> u32 {
        if self.transparent { 0 } else { ALPHA }
    }

    pub(super) fn row(&self, y: usize) -> &[u32] {
        let width = self.width as usize;
        &self.pixels[y * width..][..width]
    }

    pub(super) fn row_mut(&mut self, y: usize) -> &mut [u32] {
        let width = self.width as usize;
        &mut self.pixels[y * width..][..width]
    }

    /// Draws pixels of this image over a part of a row of another one.
    #[inline]
    fn draw_row(&self, to: &mut [u32], from: &[u32], opacity: u8) {
        match (opacity, self.transparent) {
            (0, _) => {}
            (255, true) => blend::over(to, from),
            _ => blend::over_with_opacity(to, from, !self.transparent, opacity),
        }
    }

    fn replace(&mut self, x: i32, y: i32, src: &Bitmap, src_rect: &Rect) {
        let Some(area) = Area::new(self, &Rect { x, y, ..*src_rect }) else {
            return;
        };
        let pos = (src_rect.x, src_rect.y);
        if !area.fits_pixman(pos.0, pos.1) || src.is_too_large() {
            return;
        }
        let mut inner = area;
        inner.cut(pos, (src.width, src.height));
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
        let rows = inner.rows(self, src, pos);
        rows.for_each(|(to, from)| blend::copy(to, from, set));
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

/// Rounds down.
fn multiply_alpha(pixel: u32) -> u32 {
    let alpha = pixel >> 24;
    match alpha {
        0 => 0,
        255 => pixel,
        _ => {
            let part = |shift: u32| ((pixel >> shift & 0xff) * alpha / 255) << shift;
            alpha << 24 | part(16) | part(8) | part(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::blend_mode::BlendMode;
    use super::super::color::Tone;
    use super::super::image::files;
    use super::super::mask::AlphaMask;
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
        const FACTORS: [f64; 13] = [
            f64::NEG_INFINITY,
            -1e300,
            -40_000.0,
            -1.0,
            0.0,
            1e-300,
            1e-5,
            0.3,
            1.0,
            2.0,
            1e9,
            f64::INFINITY,
            f64::NAN,
        ];
        let mut rand = Rand::default();
        for (width, height) in [(0, 0), (0, 5), (1, 1), (9, 3), (33, 17)] {
            for transparent in [false, true] {
                let mut dst = filled(20, 10, transparent, 0x8040_2010);
                let src = filled(width, height, !transparent, 0x8040_2010);
                let mask = AlphaMask::from_bitmap(&src);
                for _ in 0..2_000 {
                    let mut value = || VALUES[rand.number(0, VALUES.len() as i32 - 1) as usize];
                    let mut rect = || Rect::new(value(), value(), value(), value());
                    let (a, b) = (rect(), rect());
                    let opacity = Opacity::split(value(), value(), value());
                    let (x, y) = (value(), value());
                    dst.blit(x, y, &src, &a, opacity);
                    dst.blit_fast(x, y, &src, &a, opacity);
                    let mode = BlendMode::from_number(b.x & 31);
                    dst.mode_blit(x, y, &src, &a, opacity, mode);
                    // Not with large patterns, which take long without optimization
                    if a.width < 256 && a.height < 256 {
                        dst.tiled_blit((x, y), &a, &src, &b, opacity);
                    }
                    dst.edge_mirror_blit(x, y, &src, &a, true, true, opacity);
                    dst.clear_rect(&a);
                    let color = Color::new(9, 99, 200, x as u8);
                    dst.fill_rect(&a, color);
                    dst.compute_opacity(&a);
                    dst.color_at(x, y);

                    dst.flip_blit(x, y, &src, &a, x > 0, y > 0, opacity);
                    dst.blit_2x(&a, &src, &b);
                    dst.stretch_blit(&a, &src, &b, opacity);
                    let mut factor = || FACTORS[rand.number(0, FACTORS.len() as i32 - 1) as usize];
                    let zoom = (factor(), factor());
                    let (origin, angle) = ((b.x, b.y), factor());
                    dst.zoom_opacity_blit((x, y), origin, &src, &a, zoom, opacity);
                    dst.waver_blit((x, y), zoom, &src, &a, b.x, angle, opacity);
                    if a.width < 256 && a.height < 256 {
                        dst.rotate_zoom_opacity_blit(
                            (x, y),
                            origin,
                            &src,
                            &a,
                            angle,
                            zoom,
                            opacity,
                        );
                    }

                    let tone = Tone {
                        red: x,
                        green: y,
                        blue: b.x,
                        gray: b.y,
                    };
                    dst.tone_blit(x, y, &src, &a, tone, opacity);
                    dst.tone(tone);
                    dst.blend_blit(x, y, &src, &a, color, opacity);
                    dst.blend(color);
                    dst.hue_change_blit(x, y, &src, &a, angle);
                    dst.masked_blit(&a, &mask, (x, y), &src, origin);
                    dst.masked_fill(&a, &mask, (x, y), color);
                }
            }
        }
    }

    #[test]
    fn images_from_files() {
        let read = |bytes: &[u8], transparent, flags| {
            Bitmap::from_file(bytes, "Picture/a", transparent, flags)
        };
        let palette = [255, 128, 0, 10, 20, 30];
        let file = |lines: &[u8], width, height, chunks: &[(&[u8; 4], &[u8])]| {
            let (header, lines) = (
                files::png_header(width, height, 8, 3),
                files::deflate(lines),
            );
            let mut all: Vec<(&[u8; 4], &[u8])> = vec![(b"IHDR", &header), (b"PLTE", &palette)];
            all.extend(chunks);
            all.extend([(b"IDAT", &lines[..]), (b"IEND", &[])]);
            files::png_of(&all)
        };
        let flags = Flags {
            read_only: true,
            ..Flags::default()
        };

        let small = file(&[0, 0, 1], 2, 1, &[]);
        let image = read(&small, true, flags).unwrap();
        assert_eq!(image.pixels(), [0, 0xff0a_141e]);
        assert_eq!(image.id(), "Picture/a");
        assert_eq!(image.original_bpp(), 8);
        assert_eq!(image.image_opacity(), ImageOpacity::Alpha1Bit);
        let image = read(&small, false, flags).unwrap();
        assert_eq!(image.pixels(), [0xffff_8000, 0xff0a_141e]);
        assert_eq!(image.image_opacity(), ImageOpacity::Opaque);

        // The first color stays visible in the background of a system graphic
        let system = Flags {
            system: true,
            keep_system_background: true,
            ..flags
        };
        let image = read(&file(&[0; 34 * 49], 48, 34, &[]), true, system).unwrap();
        assert_eq!(image.pixels()[31], 0x00ff_8000);
        assert_eq!(image.pixels()[32], 0);
        assert_eq!(image.pixels()[32 * 48], 0);
        assert_eq!(image.background_color(), Color::default());

        let chipset = Flags {
            chipset: true,
            ..flags
        };
        let mut lines = vec![0; 16 * 33];
        lines[17..33].fill(1);
        let image = read(&file(&lines, 32, 16, &[]), true, chipset).unwrap();
        assert_eq!(image.tile_opacity(0, 0), ImageOpacity::Transparent);
        assert_eq!(image.tile_opacity(1, 0), ImageOpacity::Alpha1Bit);
        assert_eq!(image.tile_opacity(2, 0), ImageOpacity::Alpha8Bit);

        // Drawing does not work with so many columns
        let wide = read(&file(&[1; 32768], 32767, 1, &[]), false, flags);
        assert!(wide.unwrap().pixels().iter().all(|pixel| *pixel == 0));
    }

    #[test]
    fn all_images_together_have_a_limit() {
        const SIDE: i32 = 8192;
        let new = |side| Bitmap::new(side, side, true);
        let images = [new(SIDE).unwrap(), new(SIDE).unwrap()];
        assert!(new(SIDE).is_none() && new(400).is_none());
        assert_eq!(Bitmap::needed(400, 400, true).width(), 400);
        let file = files::png(600, 600);
        let read = || Bitmap::from_file(&file, "a", true, Flags::default());
        assert!(read().is_none());
        let small: Vec<_> = std::iter::from_fn(|| new(320)).collect();
        assert_eq!(small.len(), MAX_PIXELS / (320 * 320));
        drop((images, small));
        assert!(new(SIDE).is_some() && read().is_some());
    }

    /// Every file ends somewhere or has a wrong byte.
    #[test]
    fn damaged_files_are_safe() {
        let good = [
            files::png(37, 5),
            files::bmp(9, 5, 8),
            files::xyz(37, 5, 768 + 37 * 5),
        ];
        let mut rand = Rand::default();
        for file in good {
            let read = |bytes: &[u8]| Bitmap::from_file(bytes, "a", true, Flags::default());
            assert!(read(&file).is_some());
            for length in 0..file.len() {
                read(&file[..length]);
                let mut wrong = file.clone();
                wrong[length] = rand.number(0, 255) as u8;
                read(&wrong);
            }
        }
    }
}
