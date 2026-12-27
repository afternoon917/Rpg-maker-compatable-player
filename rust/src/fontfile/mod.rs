//! Fonts from files: what `FTFont` of `src/font.cpp` asks FreeType and HarfBuzz for. Knows
//! nothing of games; `engine::font` decides which file is used and draws the glyphs.
//!
//! All sizes and positions are in 1/64 of a pixel where a comment says "64 for each pixel".
//! All glyphs are black and white, except those of fonts with colors. A file has one of these
//! forms, with one kind of [`Strikes`] for bitmaps of fixed sizes:
//!
//! | form | extension | module |
//! |---|---|---|
//! | OpenType, TrueType, collections, WOFF | `.ttf` `.ttc` `.otf` `.woff` | `sfnt` |
//! | Windows FNT, and FON with several of them | `.fnt` `.fon` | `fnt` |
//! | Glyph Bitmap Distribution Format | `.bdf` | `bdf` |

pub mod bdf;
pub mod face;
pub mod fnt;
#[cfg(test)]
mod random_outlines;
pub mod raster;
pub mod sfnt;
pub mod shape;
mod smooth;
pub mod truetype;

use std::sync::Arc;

/// The bytes of a file as FreeType has them in memory: for WOFF the unpacked ones
pub type FileBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// A picture of a glyph
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pixels {
    /// `FT_PIXEL_MODE_MONO`: rows from the top, one byte for each pixel, 0 or 255
    Mask(Vec<u8>),
    /// `FT_PIXEL_MODE_BGRA`: the same with four bytes, B, G, R and A. Alpha is multiplied into
    /// the colors.
    Color(Vec<u8>),
}

/// `FT_GlyphSlot` after `FT_Render_Glyph`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub width: i32,
    pub height: i32,
    pub pixels: Pixels,
    /// `bitmap_left`, `bitmap_top`: from the origin on the baseline to the upper left corner,
    /// `top` grows upwards
    pub left: i32,
    pub top: i32,
    /// `advance`, 64 for each pixel
    pub advance: (i32, i32),
}

impl Glyph {
    /// A glyph without pixels, like a space. `advance` has 64 for each pixel.
    fn empty(advance: i32) -> Self {
        Self {
            width: 0,
            height: 0,
            pixels: Pixels::Mask(Vec::new()),
            left: 0,
            top: 0,
            advance: (advance, 0),
        }
    }
}

/// `FT_Glyph_Metrics`: `horiBearingX`, `horiBearingY`, `width` and `height`, 64 for each pixel
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Metrics {
    pub bearing_x: i32,
    pub bearing_y: i32,
    pub width: i32,
    pub height: i32,
}

impl Metrics {
    /// `ft_glyphslot_grid_fit_metrics`: the box around all points, made larger to whole pixels
    pub fn around(outline: &Outline) -> Self {
        let (left, bottom, right, top) = raster::control_box(outline);
        let floor = |value: i64| value & !63;
        let ceil = |value: i64| floor(value + 63);
        Self {
            bearing_x: floor(left) as i32,
            bearing_y: ceil(top) as i32,
            width: (ceil(right) - floor(left)) as i32,
            height: (ceil(top) - floor(bottom)) as i32,
        }
    }
}

/// `FT_Bitmap_Size`: a size that a font has bitmaps for
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct StrikeSize {
    /// `height`: between two lines
    pub height: i32,
    /// `y_ppem`, 64 for each pixel
    pub y_ppem: i32,
}

/// `FT_Size_Metrics` of the chosen size, 64 for each pixel
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SizeMetrics {
    pub ascender: i32,
    pub descender: i32,
    pub height: i32,
    pub max_advance: i32,
}

/// Why a driver does not open a file: the error of `FT_New_Memory_Face`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// `FT_Err_Unknown_File_Format`: FreeType tries its next driver
    UnknownFormat,
    /// Any other error: FreeType gives up
    Broken,
}

/// A font that only has bitmaps: `FT_Face` of the drivers `winfonts` and `bdf`
pub trait Strikes {
    /// `FT_Get_Font_Format`: "Windows FNT" or "BDF"
    fn format(&self) -> &'static str;

    /// `num_faces`
    fn faces(&self) -> u32;

    /// `family_name`
    fn family_name(&self) -> &str;

    /// `available_sizes`
    fn sizes(&self) -> &[StrikeSize];

    /// `FT_Select_Size`
    fn select(&mut self, size: usize) -> Option<SizeMetrics>;

    /// `FT_Get_Char_Index` with the character map that `FTFont` chooses: the one for Unicode, or
    /// else the first. 0 for a character that the font does not have.
    fn glyph_index(&self, code: u32) -> u32;

    /// `FT_Load_Glyph` and `FT_Render_Glyph`
    fn glyph(&self, index: u32) -> Option<Glyph>;
}

/// `FT_Outline`: the shape of a glyph after hinting
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Outline {
    /// x to the right, y upwards, 64 for each pixel
    pub points: Vec<(i32, i32)>,
    pub kinds: Vec<PointKind>,
    /// The last point of each contour
    pub ends: Vec<u16>,
    /// `FT_OUTLINE_EVEN_ODD_FILL`
    pub is_even_odd: bool,
    /// Bits 5 to 7 of `tags[0]` and `FT_OUTLINE_IGNORE_DROPOUTS`: how the rasterizer keeps thin
    /// lines from vanishing (`SCANTYPE` of the font's program). `None`: not at all.
    pub drop_out: Option<u8>,
}

/// `FT_CURVE_TAG`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    On,
    /// Control point of a quadratic curve
    Conic,
    /// Control point of a cubic curve
    Cubic,
}
