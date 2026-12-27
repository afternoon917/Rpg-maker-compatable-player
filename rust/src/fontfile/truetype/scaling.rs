//! Sizes: `tt_size_request` and `tt_size_reset`

use super::math::{Direction, hypot};
use super::math::{div_fix, mul_div, mul_fix, mul_fix14};
use super::tables::FaceMetrics;

/// Pixels for each em, as the program chooses them
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelSize {
    /// `FT_Set_Pixel_Sizes(face, 0, size)` where the font has no bitmaps of this size
    Any(u32),
    /// `x_ppem` and `y_ppem` of the bitmaps in the font that were chosen, with `FT_Select_Size`
    /// or because `FT_Set_Pixel_Sizes` found bitmaps of its size. A glyph that is missing in
    /// them is drawn with its outline.
    Strike(u16, u16),
    /// `FT_Set_Char_Size` where the font has no bitmaps of this size: `width` and `height`, 64 for
    /// each pixel. HarfBuzz does this.
    Exact(i32, i32),
}

/// `x_ppem` or `y_ppem` for a size with 64 for each pixel
fn whole(size: i32) -> u16 {
    ((i64::from(size) + 32) >> 6).clamp(0, 0xffff) as u16
}

/// `FT_Size_Metrics` and `TT_Size_Metrics`
#[derive(Clone, Copy, Debug, Default)]
pub struct Scaling {
    pub x_ppem: u16,
    pub y_ppem: u16,
    /// `face->size->metrics`
    pub face_scales: (i64, i64),
    /// `hinted_metrics`: from font units to 64 for each pixel
    pub x_scale: i64,
    pub y_scale: i64,
    /// `ttmetrics`: of the direction with more pixels. The programs know only this size, and how
    /// much smaller the other one is.
    pub ppem: u16,
    pub scale: i64,
    x_ratio: i64,
    y_ratio: i64,
    /// `point_size`, 64 for each point. Stays as it was when bitmaps are chosen.
    pub point_size: i64,
}

impl Scaling {
    /// `point_size` is that of the size before.
    pub fn new(size: PixelSize, face: &FaceMetrics, point_size: i64) -> Self {
        let (x_ppem, y_ppem) = match size {
            PixelSize::Any(size) => {
                let size = size.clamp(1, 0xffff) as u16;
                (size, size)
            }
            PixelSize::Strike(x, y) => (x, y),
            PixelSize::Exact(x, y) => (whole(x), whole(y)),
        };
        let units = i64::from(face.units_per_em);
        let scale_of = |ppem: u16| div_fix(i64::from(ppem) << 6, units);
        let ratio_of = |ppem: u16, other: u16| div_fix(ppem.into(), other.into());
        let whole_scales = (scale_of(x_ppem), scale_of(y_ppem));
        let face_scales = match size {
            PixelSize::Exact(x, y) => (div_fix(x.into(), units), div_fix(y.into(), units)),
            _ => whole_scales,
        };
        let (x_scale, y_scale) = if face.is_whole_size {
            whole_scales
        } else {
            face_scales
        };
        let is_wide = x_ppem >= y_ppem;
        let ppem = x_ppem.max(y_ppem);
        Self {
            x_ppem,
            y_ppem,
            face_scales,
            x_scale,
            y_scale,
            ppem,
            scale: if is_wide { x_scale } else { y_scale },
            x_ratio: if is_wide {
                0x10000
            } else {
                ratio_of(x_ppem, y_ppem)
            },
            y_ratio: if is_wide {
                ratio_of(y_ppem, x_ppem)
            } else {
                0x10000
            },
            point_size: match size {
                PixelSize::Any(_) | PixelSize::Exact(..) => mul_div(ppem.into(), 64 * 72, 72),
                PixelSize::Strike(..) => point_size,
            },
        }
    }

    /// Glyphs cannot be loaded without pixels: `Invalid_Size_Handle`.
    pub fn is_empty(&self) -> bool {
        self.x_ppem == 0 || self.y_ppem == 0
    }

    pub fn is_stretched(&self) -> bool {
        self.x_ppem != self.y_ppem
    }

    /// `Current_Ratio`: how much smaller distances in a direction are
    pub fn ratio(&self, projection: Direction) -> i64 {
        if projection.y == 0 {
            self.x_ratio
        } else if projection.x == 0 {
            self.y_ratio
        } else {
            hypot(
                mul_fix14(self.x_ratio, projection.x),
                mul_fix14(self.y_ratio, projection.y),
            )
        }
    }

    /// `Current_Ppem_Stretched`
    pub fn ppem_in(&self, projection: Direction) -> i64 {
        mul_fix(self.ppem.into(), self.ratio(projection))
    }
}
