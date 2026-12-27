//! Drawing images scaled, rotated, flipped and in waves: the functions of `src/bitmap.cpp`
//! that use `src/transform.h`.

use std::f64::consts::PI;
use std::ops::Range;

use super::area::{Area, Mask, intersect};
use super::bitmap::Bitmap;
use super::blend;
use super::blend_mode::{BlendMode, Channels};
use super::matrix::{Matrix, ONE, columns_inside, to_int};
use super::opacity::Opacity;
use super::rect::Rect;

/// What [`Bitmap::effects_blit`] does with an image. The default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub zoom_x: f64,
    pub zoom_y: f64,
    /// Rotation clockwise in radians
    pub angle: f64,
    /// Width of the waves, 0 is without waves. With waves there is no rotation.
    pub waver_depth: i32,
    /// Position of the waves in radians
    pub waver_phase: f64,
    pub blend_mode: BlendMode,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            zoom_x: 1.0,
            zoom_y: 1.0,
            angle: 0.0,
            waver_depth: 0,
            waver_phase: 0.0,
            blend_mode: BlendMode::Default,
        }
    }
}

impl Bitmap {
    /// Draws the part `src_rect` of an image so that it fills `dst_rect`.
    pub fn stretch_blit(
        &mut self,
        dst_rect: &Rect,
        src: &Bitmap,
        src_rect: &Rect,
        opacity: Opacity,
    ) {
        self.stretch(dst_rect, src, src_rect, opacity, BlendMode::Default);
    }

    fn stretch(
        &mut self,
        dst_rect: &Rect,
        src: &Bitmap,
        src_rect: &Rect,
        opacity: Opacity,
        mode: BlendMode,
    ) {
        if opacity.is_transparent() {
            return;
        }
        let zoom_x = src_rect.width as f64 / dst_rect.width as f64;
        let zoom_y = src_rect.height as f64 / dst_rect.height as f64;
        let matrix = Matrix::scale(zoom_x, zoom_y);
        let image = Transformed {
            src,
            matrix,
            pos: (
                to_int(src_rect.x as f64 / zoom_x),
                to_int(src_rect.y as f64 / zoom_y),
            ),
            mask: Mask::new(src_rect, opacity, Some(&matrix)),
            mask_pos: (0, 0),
            replace: replaces(mode, src, opacity),
            mode,
        };
        image.draw(self, dst_rect, &mut Vec::new());
    }

    /// Draws the part `src_rect` of an image scaled, with its point `origin` at `pos`.
    pub fn zoom_opacity_blit(
        &mut self,
        pos: (i32, i32),
        origin: (i32, i32),
        src: &Bitmap,
        src_rect: &Rect,
        zoom: (f64, f64),
        opacity: Opacity,
    ) {
        self.zoom(
            pos,
            origin,
            src,
            src_rect,
            zoom,
            opacity,
            BlendMode::Default,
        );
    }

    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    fn zoom(
        &mut self,
        pos: (i32, i32),
        origin: (i32, i32),
        src: &Bitmap,
        src_rect: &Rect,
        zoom: (f64, f64),
        opacity: Opacity,
        mode: BlendMode,
    ) {
        let scale = |size: i32, zoom: f64| to_int((size as f64 * zoom).floor());
        let dst_rect = Rect {
            x: pos.0.wrapping_sub(scale(origin.0, zoom.0)),
            y: pos.1.wrapping_sub(scale(origin.1, zoom.1)),
            width: scale(src_rect.width, zoom.0),
            height: scale(src_rect.height, zoom.1),
        };
        self.stretch(&dst_rect, src, src_rect, opacity, mode);
    }

    /// Draws the part `src_rect` of an image scaled and then rotated around its point `origin`,
    /// which is at `pos`. `angle` is clockwise in radians.
    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    pub fn rotate_zoom_opacity_blit(
        &mut self,
        pos: (i32, i32),
        origin: (i32, i32),
        src: &Bitmap,
        src_rect: &Rect,
        angle: f64,
        zoom: (f64, f64),
        opacity: Opacity,
    ) {
        let mode = BlendMode::Default;
        self.rotate(pos, origin, src, src_rect, angle, zoom, opacity, mode);
    }

    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    fn rotate(
        &mut self,
        pos: (i32, i32),
        origin: (i32, i32),
        src: &Bitmap,
        src_rect: &Rect,
        angle: f64,
        zoom: (f64, f64),
        opacity: Opacity,
        mode: BlendMode,
    ) {
        if opacity.is_transparent() {
            return;
        }
        let mut forward = Matrix::translation(pos.0, pos.1).multiply(Matrix::rotation(angle));
        if zoom != (1.0, 1.0) {
            forward = forward.multiply(Matrix::scale(zoom.0, zoom.1));
        }
        forward = forward.multiply(Matrix::translation(
            origin.0.wrapping_neg(),
            origin.1.wrapping_neg(),
        ));
        let [left, top, right, bottom] = forward.bounds(src_rect.width, src_rect.height);
        let mut dst_rect = Rect::new(left, top, right - left, bottom - top);
        dst_rect.adjust(&self.rect());
        if dst_rect.is_empty() {
            return;
        }
        let Some(matrix) = forward.inverse() else {
            return;
        };
        let part;
        let mut src = src;
        if *src_rect != src.rect() {
            match src.part_of_memory(src_rect) {
                Some(bitmap) => part = bitmap,
                None => return,
            }
            src = &part;
        }
        let image = Transformed {
            src,
            matrix,
            pos: (dst_rect.x, dst_rect.y),
            mask: Mask::new(src_rect, opacity, Some(&matrix)),
            mask_pos: (dst_rect.x, dst_rect.y),
            replace: mode == BlendMode::NormalWithoutAlpha && opacity.is_opaque(),
            mode,
        };
        image.draw(self, &dst_rect, &mut Vec::new());
    }

    /// Draws the part `src_rect` of an image scaled at `pos`, every row moved by a sine wave.
    /// `phase` is in radians.
    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    pub fn waver_blit(
        &mut self,
        pos: (i32, i32),
        zoom: (f64, f64),
        src: &Bitmap,
        src_rect: &Rect,
        depth: i32,
        phase: f64,
        opacity: Opacity,
    ) {
        let mode = BlendMode::Default;
        self.waver(pos, zoom, src, src_rect, (depth, phase), opacity, mode);
    }

    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    fn waver(
        &mut self,
        pos: (i32, i32),
        zoom: (f64, f64),
        src: &Bitmap,
        src_rect: &Rect,
        (depth, phase): (i32, f64),
        opacity: Opacity,
        mode: BlendMode,
    ) {
        if opacity.is_transparent() {
            return;
        }
        let matrix = Matrix::scale(1.0 / zoom.0, 1.0 / zoom.1);
        let mut image = Transformed {
            src,
            matrix,
            pos: (0, 0),
            mask: Mask::new(src_rect, opacity, Some(&matrix)),
            mask_pos: (0, 0),
            replace: replaces(mode, src, opacity),
            mode,
        };
        let (x, y) = pos;
        let width = to_int((src_rect.width as f64 * zoom.0).floor());
        let height = to_int((src_rect.height as f64 * zoom.1).floor());
        let (src_x, src_y) = (src_rect.x as f64 * zoom.0, src_rect.y as f64 * zoom.1);
        let first = y.min(0).saturating_neg();
        let end = height.min(self.height().saturating_sub(y));
        let mut buffer = Vec::new();
        for row in first..end {
            // Sic: the wave begins at the top of the screen, also when the image begins above
            let position = (row - first) as f64 * (2.0 * PI) / (32.0 * zoom.1);
            let offset = to_int(2.0 * zoom.0 * depth as f64 * (phase + position).sin());
            image.pos = (to_int(src_x), to_int(src_y + row as f64));
            image.mask_pos = (0, row);
            let dst_rect = Rect::new(x.wrapping_add(offset), y + row, width, 1);
            image.draw(self, &dst_rect, &mut buffer);
        }
    }

    /// Draws the part `src_rect` of an image with its point `origin` at `pos`, with all
    /// effects of a sprite.
    pub fn effects_blit(
        &mut self,
        pos: (i32, i32),
        origin: (i32, i32),
        src: &Bitmap,
        src_rect: &Rect,
        opacity: Opacity,
        effects: &Effects,
    ) {
        let zoom = (effects.zoom_x, effects.zoom_y);
        let mode = effects.blend_mode;
        if effects.waver_depth != 0 {
            let scaled = |pos: i32, origin: i32, zoom| to_int(pos as f64 - origin as f64 * zoom);
            self.waver(
                (
                    scaled(pos.0, origin.0, zoom.0),
                    scaled(pos.1, origin.1, zoom.1),
                ),
                zoom,
                src,
                src_rect,
                (effects.waver_depth, effects.waver_phase),
                opacity,
                mode,
            );
        } else if effects.angle != 0.0 {
            let angle = effects.angle;
            self.rotate(pos, origin, src, src_rect, angle, zoom, opacity, mode);
        } else if zoom != (1.0, 1.0) {
            self.zoom(pos, origin, src, src_rect, zoom, opacity, mode);
        } else {
            let (x, y) = (pos.0.wrapping_sub(origin.0), pos.1.wrapping_sub(origin.1));
            self.mode_blit(x, y, src, src_rect, opacity, mode);
        }
    }

    /// [`Bitmap::blit`] with another way to mix the pixels
    pub fn mode_blit(
        &mut self,
        x: i32,
        y: i32,
        src: &Bitmap,
        src_rect: &Rect,
        opacity: Opacity,
        mode: BlendMode,
    ) {
        if mode == BlendMode::Default {
            return self.blit(x, y, src, src_rect, opacity);
        }
        if opacity.is_transparent() {
            return;
        }
        let image = Transformed {
            src,
            matrix: Matrix::IDENTITY,
            pos: (src_rect.x, src_rect.y),
            mask: Mask::new(src_rect, opacity, None),
            mask_pos: (0, 0),
            replace: replaces(mode, src, opacity),
            mode,
        };
        image.draw(self, &Rect { x, y, ..*src_rect }, &mut Vec::new());
    }

    /// Draws the part `src_rect` of an image at `x`, `y`, `horizontal` with left and right
    /// swapped, `vertical` upside down.
    #[expect(clippy::too_many_arguments, reason = "the same as in the original")]
    pub fn flip_blit(
        &mut self,
        x: i32,
        y: i32,
        src: &Bitmap,
        src_rect: &Rect,
        horizontal: bool,
        vertical: bool,
        opacity: Opacity,
    ) {
        if opacity.is_transparent() {
            return;
        }
        if !horizontal && !vertical {
            return self.blit(x, y, src, src_rect, opacity);
        }
        let opposite = |flip, size: i32, start: i32, length| {
            if flip {
                size.wrapping_sub(start).wrapping_sub(length)
            } else {
                start
            }
        };
        let image = Transformed {
            src,
            matrix: Matrix::flip(horizontal, vertical, src.width(), src.height()),
            pos: (
                opposite(horizontal, src.width(), src_rect.x, src_rect.width),
                opposite(vertical, src.height(), src_rect.y, src_rect.height),
            ),
            mask: Mask::new(src_rect, opacity, None),
            mask_pos: (0, 0),
            replace: opacity.is_opaque() && src.is_opaque(),
            mode: BlendMode::Default,
        };
        image.draw(self, &Rect { x, y, ..*src_rect }, &mut Vec::new());
    }

    /// Flips this image.
    pub fn flip(&mut self, horizontal: bool, vertical: bool) {
        if self.is_too_large() || self.rect().is_empty() {
            return;
        }
        let width = self.width() as usize;
        if vertical {
            let mut rows = self.pixels_mut().chunks_exact_mut(width);
            while let (Some(top), Some(bottom)) = (rows.next(), rows.next_back()) {
                top.swap_with_slice(bottom);
            }
        }
        if horizontal {
            let rows = self.pixels_mut().chunks_exact_mut(width);
            rows.for_each(|row| row.reverse());
        }
    }

    /// Draws an image in double size into `dst_rect`. The corner of `src_rect` counts in
    /// pixels of the result, its size does not count.
    pub fn blit_2x(&mut self, dst_rect: &Rect, src: &Bitmap, src_rect: &Rect) {
        let image = Transformed {
            src,
            matrix: Matrix::scale(0.5, 0.5),
            pos: (src_rect.x, src_rect.y),
            mask: Mask::Uniform(255),
            mask_pos: (0, 0),
            replace: true,
            mode: BlendMode::Default,
        };
        image.draw(self, dst_rect, &mut Vec::new());
    }
}

/// `GetOperator`: whether the old pixels are overwritten.
fn replaces(mode: BlendMode, src: &Bitmap, opacity: Opacity) -> bool {
    let has_no_alpha = match mode {
        BlendMode::Default => src.is_opaque(),
        mode => mode == BlendMode::NormalWithoutAlpha,
    };
    has_no_alpha && opacity.is_opaque()
}

/// A drawing operation of pixman with an image that has a transformation.
struct Transformed<'a> {
    src: &'a Bitmap,
    matrix: Matrix,
    /// The point that belongs to the corner of the target, before the transformation
    pos: (i32, i32),
    mask: Mask,
    mask_pos: (i32, i32),
    /// Overwrites the old pixels, also with the nothing around the image
    replace: bool,
    mode: BlendMode,
}

impl Transformed<'_> {
    /// Number of pixels that are taken from the image before they are drawn.
    const PIECE: usize = 256;

    /// `buffer` is only a place for pixels, so that not every row of a wave needs a new one.
    fn draw(&self, dst: &mut Bitmap, dst_rect: &Rect, buffer: &mut Vec<u32>) {
        let Some(area) = Area::new(dst, dst_rect) else {
            return;
        };
        let (width, height) = (self.src.width(), self.src.height());
        let (columns, rows) = area.source_ranges(self.pos);
        let first = (columns.start, rows.start);
        let Some(covers) = self.matrix.covers(columns, rows, width, height) else {
            return;
        };
        if self.src.is_too_large() || !self.mask.fits_pixman(&area, self.mask_pos) {
            return;
        }
        let is_opaque = covers && self.mask.is_opaque() && !self.src.is_transparent();
        let is_special = self.mode.is_special() && !self.replace;
        let replace = self.replace || is_opaque && !is_special;
        let set = if replace && !dst.is_transparent() && self.keeps_unused_byte(covers) {
            0
        } else {
            self.src.unused_alpha()
        };

        // Pixels and opacities of a row
        let mut special = is_special.then(|| (vec![0; area.width], vec![0; area.width]));
        let channels = Channels {
            has_alpha: dst.is_transparent(),
            is_opaque,
            opacity_unit: match self.mask {
                Mask::Uniform(255) | Mask::Split { .. } => Channels::BYTE,
                Mask::Uniform(_) => Channels::UPPER_BYTE,
            },
        };
        let [step_x, step_y] = self.matrix.step();
        let is_scale = self.matrix.is_scale();
        let mut inside = 0..0;
        // The row of the image that was drawn last, if it can be the same again
        let mut last_row = None;
        for row in 0..area.height {
            let [x, y] = self.matrix.center(first.0, first.1 + row as i32);
            // Without rotation the columns are the same in all rows
            if row == 0 || !is_scale {
                inside = columns_inside(x, step_x, width, area.width);
            }
            let columns = intersect(&inside, &columns_inside(y, step_y, height, area.width));
            // A position on the border belongs to the pixel before it
            let samples = Samples {
                src: self.src,
                position: [x as i32 - 1, y as i32 - 1],
                step: [step_x, step_y],
                set,
            };
            let source_row = is_scale.then_some(samples.position[1] >> 16);
            let is_same = source_row.is_some() && source_row == last_row;
            last_row = source_row;
            if replace && is_same {
                area.repeat_row(dst, row);
                continue;
            }
            let to = area.row_mut(dst, row);
            if replace {
                to[..columns.start].fill(0);
                to[columns.end..].fill(0);
                samples.read(columns.start, &mut to[columns]);
                continue;
            }
            let mask_x = self.mask_pos.0.wrapping_add(area.skip_x as i32);
            let mask_y = self.mask_pos.1.wrapping_add((area.skip_y + row) as i32);
            let parts = self.mask.parts(mask_x, mask_y, area.width);
            if let Some((pixels, opacities)) = &mut special {
                // Also what is outside of the image counts
                pixels.fill(0);
                samples.read(columns.start, &mut pixels[columns]);
                opacities.fill(0);
                for (part, opacity) in parts {
                    opacities[part].fill(opacity);
                }
                self.mode.draw(to, pixels, opacities, channels);
                continue;
            }
            if !is_scale {
                for (part, opacity) in parts {
                    let columns = intersect(&columns, &part);
                    samples.draw(columns.clone(), &mut to[columns], opacity);
                }
                continue;
            }
            if columns.is_empty() {
                continue;
            }
            // Pixels for the columns
            let (from, is_opaque) = match samples.unchanged(&columns) {
                Some(pixels) => (pixels, set != 0),
                None => {
                    if !is_same {
                        buffer.resize(columns.len(), 0);
                        samples.read(columns.start, buffer);
                    }
                    (&buffer[..], false)
                }
            };
            for (part, opacity) in parts {
                let part = intersect(&columns, &part);
                let from = &from[part.start - columns.start..][..part.len()];
                let to = &mut to[part];
                match (opacity, is_opaque) {
                    (0, _) => {}
                    (255, false) => blend::over(to, from),
                    (255, true) => blend::copy(to, from, set),
                    _ => blend::over_with_opacity(to, from, is_opaque, opacity),
                }
            }
        }
    }

    /// Whether the unused byte of an image without alpha channel is copied as it is to another
    /// one. That depends on the special function that pixman has for the case.
    fn keeps_unused_byte(&self, covers: bool) -> bool {
        if self.matrix == Matrix::IDENTITY || self.matrix.is_quarter_turn() {
            covers
        } else {
            self.matrix.is_scale() && (covers || self.matrix.step()[0] > 0)
        }
    }
}

/// The pixels of an image for one row of the target.
struct Samples<'a> {
    src: &'a Bitmap,
    /// For the first column
    position: [i32; 2],
    /// From one column to the next
    step: [i32; 2],
    /// Bits that are set in all pixels
    set: u32,
}

impl Samples<'_> {
    /// Reads the pixels from a column on. All have to be inside of the image.
    fn read(&self, column: usize, to: &mut [u32]) {
        if to.is_empty() {
            return;
        }
        let [step_x, step_y] = self.step;
        let at = |start: i32, step: i32| start.wrapping_add((column as i32).wrapping_mul(step));
        let (x, y) = (at(self.position[0], step_x), at(self.position[1], step_y));
        if step_y != 0 {
            let (pixels, width) = (self.src.pixels(), self.src.width() as usize);
            let (mut x, mut y) = (x, y);
            for to in to {
                *to = pixels[(y >> 16) as usize * width + (x >> 16) as usize] | self.set;
                x = x.wrapping_add(step_x);
                y = y.wrapping_add(step_y);
            }
            return;
        }
        let row = self.src.row((y >> 16) as usize);
        let first = (x >> 16) as usize;
        match step_x {
            ONE => blend::copy(to, &row[first..first + to.len()], self.set),
            -65536 => {
                let from = row[..=first].iter().rev();
                to.iter_mut()
                    .zip(from)
                    .for_each(|(to, from)| *to = from | self.set);
            }
            _ if self.set == 0 => pick(to, row, x, step_x, |pixel| pixel),
            _ => pick(to, row, x, step_x, |pixel| pixel | self.set),
        }
    }

    /// The pixels for columns that have the same distance in the image, without `set`.
    fn unchanged(&self, columns: &Range<usize>) -> Option<&[u32]> {
        if self.step != [ONE, 0] {
            return None;
        }
        let first = (self.position[0] >> 16) + columns.start as i32;
        let row = self.src.row((self.position[1] >> 16) as usize);
        Some(&row[first as usize..][..columns.len()])
    }

    fn draw(&self, columns: Range<usize>, to: &mut [u32], opacity: u8) {
        if opacity == 0 {
            return;
        }
        let mut pixels = [0; Transformed::PIECE];
        let starts = columns.step_by(Transformed::PIECE);
        for (start, to) in starts.zip(to.chunks_mut(Transformed::PIECE)) {
            let pixels = &mut pixels[..to.len()];
            self.read(start, pixels);
            if opacity == 255 {
                blend::over(to, pixels);
            } else {
                blend::over_with_opacity(to, pixels, false, opacity);
            }
        }
    }
}

/// Copies the pixel at the position `x` for every step.
#[inline(always)]
fn pick(to: &mut [u32], from: &[u32], x: i32, step: i32, change: impl Fn(u32) -> u32) {
    let (mut x, step) = (x as u32, step as u32);
    let mut next = || {
        let pixel = from[(x >> 16) as usize];
        x = x.wrapping_add(step);
        change(pixel)
    };
    // The compiler does not unroll loops with a check for the length
    let (blocks, rest) = to.as_chunks_mut::<8>();
    for block in blocks {
        block.fill_with(&mut next);
    }
    rest.fill_with(next);
}
