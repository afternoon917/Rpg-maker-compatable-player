//! Which part of an image is drawn on, and with which opacity.

use std::ops::Range;

use super::bitmap::Bitmap;
use super::matrix::{Matrix, columns_inside};
use super::opacity::Opacity;
use super::rect::Rect;

/// The part of a drawing operation inside of the image that is drawn on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    /// Number of columns and rows that were cut off at the left and at the top
    pub skip_x: usize,
    pub skip_y: usize,
}

impl Area {
    /// `None` when nothing of `rect` is inside of `dst`.
    pub fn new(dst: &Bitmap, rect: &Rect) -> Option<Self> {
        let (x, y) = (rect.x.max(0), rect.y.max(0));
        let width = rect.right().min(dst.width()).checked_sub(x)?;
        let height = rect.bottom().min(dst.height()).checked_sub(y)?;
        (width > 0 && height > 0).then_some(Self {
            x: x as usize,
            y: y as usize,
            width: width as usize,
            height: height as usize,
            skip_x: x.wrapping_sub(rect.x) as u32 as usize,
            skip_y: y.wrapping_sub(rect.y) as u32 as usize,
        })
    }

    /// The columns and rows of the source, when `x`, `y` in it belongs to the corner of the
    /// operation.
    pub fn source_ranges(&self, (x, y): (i32, i32)) -> (Range<i32>, Range<i32>) {
        let range = |start: i32, skip: usize, size: usize| {
            let start = start.wrapping_add(skip as i32);
            start..start.saturating_add(size as i32)
        };
        (
            range(x, self.skip_x, self.width),
            range(y, self.skip_y, self.height),
        )
    }

    /// pixman draws nothing at all when the part of the source, which begins at
    /// `x`, `y`, needs coordinates of more than 16 bits, with one pixel more at
    /// every side.
    pub fn fits_pixman(&self, x: i32, y: i32) -> bool {
        let (columns, rows) = self.source_ranges((x, y));
        let fits = |range: Range<i32>| range.start > i16::MIN as i32 && range.end < i16::MAX as i32;
        fits(columns) && fits(rows)
    }

    /// Removes the rows and columns that are outside of a source with this size, when its point
    /// `pos` belongs to the corner of the operation. Only after [`Area::fits_pixman`].
    pub fn cut(&mut self, pos: (i32, i32), size: (i32, i32)) {
        let cut = |start: &mut usize, skip: &mut usize, count: &mut usize, from: i32, end: i32| {
            let first = from.wrapping_add(*skip as i32);
            let before = ((-first).max(0) as usize).min(*count);
            let after = (first + *count as i32 - end).max(0) as usize;
            *start += before;
            *skip += before;
            *count = (*count - before).saturating_sub(after);
        };
        let Self {
            x,
            y,
            width,
            height,
            skip_x,
            skip_y,
        } = self;
        cut(x, skip_x, width, pos.0, size.0);
        cut(y, skip_y, height, pos.1, size.1);
        if self.width == 0 {
            self.height = 0;
        }
    }

    /// The point of the source for the first pixel of a row of the area. Only after
    /// [`Area::cut`].
    pub fn source_point(&self, pos: (i32, i32), row: usize) -> (usize, usize) {
        let x = pos.0.wrapping_add(self.skip_x as i32) as usize;
        let y = pos.1.wrapping_add((self.skip_y + row) as i32) as usize;
        (x, y)
    }

    /// The pixels of all rows of the area and of the source for them. Only after [`Area::cut`].
    pub fn rows<'a>(
        &self,
        dst: &'a mut Bitmap,
        src: &'a Bitmap,
        pos: (i32, i32),
    ) -> impl Iterator<Item = (&'a mut [u32], &'a [u32])> {
        let Area {
            x,
            y,
            width,
            height,
            ..
        } = *self;
        let (src_x, src_y) = self.source_point(pos, 0);
        let (dst_width, src_width) = (dst.width() as usize, src.width() as usize);
        let to = dst.pixels_mut().chunks_exact_mut(dst_width.max(1)).skip(y);
        let from = src.pixels().chunks_exact(src_width.max(1)).skip(src_y);
        to.zip(from)
            .take(height)
            .map(move |(to, from)| (&mut to[x..x + width], &from[src_x..src_x + width]))
    }

    pub fn row_mut<'a>(&self, dst: &'a mut Bitmap, row: usize) -> &'a mut [u32] {
        &mut dst.row_mut(self.y + row)[self.x..self.x + self.width]
    }

    /// Copies the row before `row`.
    pub fn repeat_row(&self, dst: &mut Bitmap, row: usize) {
        let width = dst.width() as usize;
        let start = (self.y + row) * width + self.x;
        let before = start - width;
        dst.pixels_mut()
            .copy_within(before..before + self.width, start);
    }

    pub fn clear(&self, dst: &mut Bitmap) {
        for row in 0..self.height {
            self.row_mut(dst, row).fill(0);
        }
    }
}

/// Opacity of every pixel of a drawing operation (`CreateMask`).
#[derive(Clone, Copy)]
pub enum Mask {
    Uniform(u8),
    /// The original stretches an image of one column and two rows over the source and moves it
    /// by the split. The rounding decides which row has which opacity for tall images.
    Split {
        top: u8,
        bottom: u8,
        matrix: Matrix,
    },
}

impl Mask {
    /// `transform` is what the operation does with the source.
    pub fn new(src_rect: &Rect, opacity: Opacity, transform: Option<&Matrix>) -> Self {
        if opacity.is_opaque() {
            return Mask::Uniform(255);
        }
        // Sic: only the lowest byte counts
        let (top, bottom) = (opacity.top as u8, opacity.bottom as u8);
        if !opacity.is_split() {
            return Mask::Uniform(top);
        }
        let scale = Matrix::scale(1.0 / src_rect.width as f64, 1.0 / src_rect.height as f64);
        // Sic: only 16 bits of the split count, large ones become negative
        let matrix = scale.multiply(Matrix::translation(0, opacity.split));
        Mask::Split {
            top,
            bottom,
            matrix: transform.map_or(matrix, |transform| matrix.multiply(*transform)),
        }
    }

    pub fn is_opaque(&self) -> bool {
        matches!(self, Mask::Uniform(255))
    }

    /// Whether pixman draws something. `pos` is the point of the mask at the corner of the
    /// operation.
    pub fn fits_pixman(&self, area: &Area, pos: (i32, i32)) -> bool {
        match self {
            Mask::Uniform(255) => true,
            Mask::Uniform(_) => area.fits_pixman(pos.0, pos.1),
            Mask::Split { matrix, .. } => {
                let (columns, rows) = area.source_ranges(pos);
                matrix.covers(columns, rows, 1, 2).is_some()
            }
        }
    }

    /// The parts of a row that are drawn and their opacity. `x`, `y` is the point of the mask
    /// for the first of `count` columns.
    pub fn parts(&self, x: i32, y: i32, count: usize) -> [(Range<usize>, u8); 2] {
        match self {
            Mask::Uniform(opacity) => [(0..count, *opacity), (0..0, 0)],
            Mask::Split {
                top,
                bottom,
                matrix,
            } => {
                let ([x, y], [step_x, step_y]) = (matrix.center(x, y), matrix.step());
                let columns = columns_inside(x, step_x, 1, count);
                [(0, *top), (1, *bottom)].map(|(row, opacity)| {
                    let rows = columns_inside(y - (row << 16), step_y, 1, count);
                    (intersect(&columns, &rows), opacity)
                })
            }
        }
    }
}

pub fn intersect(a: &Range<usize>, b: &Range<usize>) -> Range<usize> {
    let start = a.start.max(b.start);
    start..a.end.min(b.end).max(start)
}
