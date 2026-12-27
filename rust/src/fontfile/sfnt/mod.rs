//! OpenType fonts: files with a list of tables (`.ttf`, `.otf`), collections of them (`.ttc`) and
//! the packed form for web pages (`.woff`). Does what the drivers `truetype` and `cff` of
//! FreeType 2.15 do together with `sfnt`.
//!
//! | what | module |
//! |---|---|
//! | the list of tables, collections, unpacking | `directory`, `woff` |
//! | which font is accepted, and what it has | `face` |
//! | characters, names of glyphs, name of the font | `cmap`, `glyph_names`, `names` |
//! | TrueType outlines | [`super::truetype`] |
//! | PostScript outlines | `cff`, `postscript` |
//! | bitmaps, also with colors | `bitmaps` |
//! | glyphs made of layers with colors | `color`, [`super::smooth`] |
//!
//! Left out because no game has them: the tables for more than 65,535 glyphs from 2025, and
//! PostScript fonts without the table `head`, or without any tables, which FreeType opens.

mod bitmaps;
mod cff;
mod cmap;
mod color;
mod directory;
mod face;
mod glyph_names;
mod names;
mod postscript;
mod read;
mod shapes;
#[cfg(test)]
mod tests;
mod woff;

use super::raster::{self, Setting};
use super::truetype::math::{div_fix, mul_div, mul_fix};
use super::truetype::{PixelSize, TrueType, size_metrics};
use super::{FileBytes, Glyph, Metrics, Outline, Pixels, SizeMetrics, StrikeSize, shape};
use bitmaps::{Bitmap, BitmapTables, Strike};
use cmap::{CharacterMaps, Encoding};
use face::{Face, Shapes};
use postscript::PostScript;
use shapes::Shape;
use skrifa::ScalerFont;
use std::cell::{OnceCell, RefCell};
use std::sync::Arc;

/// FreeType uses finer steps for outlines of smaller fonts (`FT_OUTLINE_HIGH_PRECISION`).
const PRECISE_BELOW: u16 = 24;

/// `FT_Face` with its size
pub struct Font {
    file: FileBytes,
    face: Face,
    face_count: u32,
    maps: CharacterMaps,
    shapes: Outlines,
    size: Size,
    /// The font for layers with colors at this size
    smooth: OnceCell<Option<ScalerFont>>,
}

enum Outlines {
    None,
    TrueType(RefCell<Box<TrueType>>),
    PostScript(Box<PostScript>),
}

/// `FT_Size`
#[derive(Clone, Copy, Default)]
struct Size {
    x_ppem: u16,
    y_ppem: u16,
    x_scale: i64,
    y_scale: i64,
    /// 64 for each pixel
    width: i32,
    metrics: SizeMetrics,
    /// `strike_index`
    strike: Option<usize>,
}

/// Why there is no picture of a glyph
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The program takes the glyph from another font.
    Missing,
    /// A font with colors: the original program stops with a message.
    BrokenColor,
}

/// `FT_GlyphSlot` after `FT_Load_Glyph`
enum Slot {
    Bitmap(Bitmap),
    /// With contours that have their own mode for thin lines
    Outline(Outline, Vec<(u16, u8)>),
}

impl Font {
    /// `FT_New_Memory_Face`. `face` counts the fonts of a collection. `None` if FreeType refuses
    /// the file.
    pub fn open(file: FileBytes, face: u32) -> Option<Self> {
        let bytes = (*file).as_ref();
        let file = if bytes.starts_with(b"wOFF") {
            Arc::new(woff::unpack(bytes)?)
        } else {
            file
        };
        let bytes = (*file).as_ref();
        let (face, shapes, mut maps, face_count) = Face::open(bytes, face)?;
        let shapes = match shapes {
            Shapes::None => Outlines::None,
            Shapes::TrueType(shapes) => Outlines::TrueType(RefCell::new(shapes)),
            Shapes::PostScript(programs) => {
                let place = |tag| {
                    let table = face.directory.find(bytes, tag);
                    bytes.len() - table.bytes.len()..bytes.len()
                };
                let outlines = place(Face::postscript_tag(programs.is_cff2));
                let count = face.glyph_count;
                let shapes = PostScript::open(&file, outlines, programs, place(b"head"), count)?;
                Outlines::PostScript(Box::new(shapes))
            }
        };
        maps.choose_for_drawing();
        Some(Self {
            file,
            face,
            face_count,
            maps,
            shapes,
            size: Size::default(),
            smooth: OnceCell::new(),
        })
    }

    /// The file as [`Self::open`] wants it for another font of the same file
    pub fn file(&self) -> &FileBytes {
        &self.file
    }

    /// Uses the characters as `FTFont` does. [`Self::open`] does the same.
    pub fn choose_map_for_drawing(&mut self) {
        self.maps.choose_for_drawing();
    }

    /// Uses the characters as `hb_ft_font_set_funcs` does: those of a font for symbols first.
    pub fn choose_map_for_shaping(&mut self) {
        self.maps.choose_for_shaping();
    }

    fn bytes(&self) -> &[u8] {
        (*self.file).as_ref()
    }

    /// `num_faces`
    pub fn face_count(&self) -> u32 {
        self.face_count
    }

    /// `family_name`. Empty if the font has none.
    pub fn family_name(&self) -> &str {
        &self.face.family
    }

    /// `num_glyphs`
    pub fn glyph_count(&self) -> u32 {
        self.face.glyph_count
    }

    /// `units_per_EM`
    pub fn units_per_em(&self) -> u16 {
        self.face.units_per_em
    }

    /// `FT_HAS_COLOR`
    pub fn has_color(&self) -> bool {
        self.face.has_color()
    }

    /// `FT_IS_SCALABLE`
    pub fn is_scalable(&self) -> bool {
        self.face.is_scalable
    }

    /// `available_sizes`
    pub fn sizes(&self) -> impl ExactSizeIterator<Item = StrikeSize> {
        self.face.strikes.iter().map(Strike::size)
    }

    /// `usWinAscent` and `usWinDescent` in font units, or if both are 0 `Ascender` and
    /// `-Descender` of `hhea`: `FTFont::SetSize` computes the size of a font with outlines from
    /// their sum, and the baseline from the first. `None` without the table `OS/2`.
    pub fn windows_height(&self) -> Option<(i32, i32)> {
        self.face.windows_height
    }

    /// `face->size->metrics`
    pub fn size_metrics(&self) -> SizeMetrics {
        self.size.metrics
    }

    /// `x_scale` and `y_scale` of `face->size->metrics`: from font units to 64 for each pixel,
    /// with `FT_MulFix`
    pub fn scales(&self) -> (i64, i64) {
        (self.size.x_scale, self.size.y_scale)
    }

    /// `FT_Set_Pixel_Sizes(face, 0, size)`. `None` if the font has no such size.
    pub fn set_pixel_size(&mut self, size: u32) -> Option<SizeMetrics> {
        let size = size.clamp(1, 0xffff);
        self.request((size * 64) as i32, (size * 64) as i32, PixelSize::Any(size))
    }

    /// `FT_Request_Size`
    fn request(&mut self, width: i32, height: i32, size: PixelSize) -> Option<SizeMetrics> {
        let whole = |size: i32| (i64::from(size) + 32) >> 6;
        let ppem = (whole(width), whole(height));
        // `FT_Match_Size`: bitmaps of exactly this size come first.
        let mut strikes = self.face.strikes.iter();
        let is_same = |strike: &Strike| (strike.x_ppem.into(), strike.y_ppem.into()) == ppem;
        if let Some(strike) = strikes.position(is_same) {
            return self.select(strike);
        }
        // `FT_Request_Metrics`
        self.size = Size::default();
        if !self.face.is_scalable {
            return None;
        }
        let scale = |size: i32| div_fix(size.into(), self.face.units_per_em.into());
        let (x_scale, y_scale) = (scale(width), scale(height));
        self.size = Size {
            x_ppem: u16::try_from(ppem.0).ok()?,
            y_ppem: u16::try_from(ppem.1).ok()?,
            x_scale,
            y_scale,
            width,
            metrics: size_metrics(&self.face.metrics, x_scale, y_scale),
            strike: None,
        };
        self.set_shapes_size(size);
        Some(self.size.metrics)
    }

    /// `FT_Select_Size`: `index` is one of [`Self::sizes`].
    pub fn select(&mut self, index: usize) -> Option<SizeMetrics> {
        let strike = *self.face.strikes.get(index)?;
        let (x_ppem, y_ppem) = (strike.x_ppem, strike.y_ppem);
        let width = i32::from(x_ppem) * 64;
        let (mut x_scale, mut y_scale) = strike.scales;
        let mut metrics = strike.metrics;
        if self.face.is_scalable {
            metrics = size_metrics(&self.face.metrics, x_scale, y_scale);
        } else if let Outlines::PostScript(_) = self.shapes {
            // `FT_Select_Metrics`
            (x_scale, y_scale) = (0x10000, 0x10000);
            metrics = SizeMetrics {
                ascender: i32::from(y_ppem) * 64,
                descender: 0,
                height: strike.size().height * 64,
                max_advance: width,
            };
        }
        let strike = Some(index);
        self.size = Size {
            x_ppem,
            y_ppem,
            x_scale,
            y_scale,
            width,
            metrics,
            strike,
        };
        self.set_shapes_size(PixelSize::Strike(x_ppem, y_ppem));
        Some(metrics)
    }

    fn set_shapes_size(&mut self, size: PixelSize) {
        self.smooth.take();
        match &mut self.shapes {
            Outlines::None => (),
            Outlines::TrueType(shapes) => _ = shapes.get_mut().set_size(size),
            // Both directions have the same size as far as pictures are made of outlines.
            Outlines::PostScript(shapes) => shapes.set_size(self.size.width as f32 / 64.0),
        }
    }

    /// `FT_Get_Char_Index`: 0 for a character that the font does not have
    pub fn glyph_index(&self, code: u32) -> u32 {
        let cmap = self.face.directory.find(self.bytes(), b"cmap");
        self.maps.glyph(cmap.inside(), code, self.face.glyph_count)
    }

    fn outline_advance(&self, glyph: u32) -> Option<i32> {
        match &self.shapes {
            Outlines::None => None,
            Outlines::TrueType(shapes) => {
                let tables = self.face.tables(self.bytes());
                shapes.borrow_mut().advance(&tables, glyph)
            }
            Outlines::PostScript(shapes) => self.postscript_advance(shapes, glyph),
        }
    }

    fn postscript_advance(&self, shapes: &PostScript, glyph: u32) -> Option<i32> {
        let has_widths = self.face.width_count(self.bytes()) != 0;
        let width = has_widths.then(|| self.face.widths(self.bytes(), glyph).1);
        let advance = shapes.advance(glyph, width, self.size.width as f32 / 64.0)?;
        Some(advance.clamp(-1 << 30, 1 << 30) as i32)
    }

    /// `advance.x` after `FT_Load_Glyph` with the flags of `FTFont::vGetSize`, 64 for each pixel.
    /// `None` if that fails.
    pub fn loaded_advance(&self, glyph: u32) -> Option<i32> {
        if self.has_color()
            && self.load_bitmap(glyph).is_none()
            && let Outlines::TrueType(shapes) = &self.shapes
        {
            // It was loaded with colors before.
            shapes.borrow_mut().change_render_mode();
        }
        self.load(glyph).map(|(_, advance)| advance)
    }

    /// `FT_Load_Glyph` and `FT_Render_Glyph` with the flags of `FTFont::vRender`
    pub fn glyph(&self, glyph: u32) -> Result<Glyph, Failure> {
        if self.has_color() {
            return self.color_glyph(glyph).ok_or(Failure::BrokenColor);
        }
        let (slot, advance) = self.load(glyph).ok_or(Failure::Missing)?;
        self.render(slot, advance).ok_or(Failure::Missing)
    }

    /// A glyph of a font with colors, which can be black, too
    fn color_glyph(&self, glyph: u32) -> Option<Glyph> {
        let has_bitmap = self.load_bitmap(glyph).is_some_and(|bitmap| bitmap.is_ok());
        if !has_bitmap {
            if self.face.has_drawing(self.bytes(), glyph) {
                return None;
            }
            let picture = self.layers(glyph);
            if picture.is_some() {
                return picture;
            }
            if let Outlines::TrueType(shapes) = &self.shapes {
                shapes.borrow_mut().change_render_mode();
            }
        }
        // The program loads it a second time then, and does not look if that works.
        let (slot, advance) = self.load(glyph)?;
        let picture = self.render(slot, advance);
        Some(picture.unwrap_or_else(|| Glyph::empty(advance)))
    }

    /// Draws the layers of a glyph with colors.
    fn layers(&self, glyph: u32) -> Option<Glyph> {
        let layers = self.face.layers.as_ref()?;
        let colr = self.face.directory.find(self.bytes(), b"COLR");
        let ppem = (self.size.x_ppem, self.size.y_ppem);
        let count = self.face.glyph_count;
        let tables = self.face.tables(self.bytes());
        let load = |glyph| {
            let Outlines::TrueType(shapes) = &self.shapes else {
                return shapes::load(self.smooth_font()?, glyph);
            };
            let original = shapes.borrow_mut().load(&tables, glyph)?;
            if original.outline.points.is_empty() {
                return Some(Shape {
                    outline: original.outline,
                    has_overlaps: false,
                    advance: original.advance,
                });
            }
            let mut shape = shapes::load(self.smooth_font()?, glyph)?;
            let outline = shapes::without_middles(&shape.outline, &original.outline);
            shape.outline = outline.unwrap_or(shape.outline);
            Some(shape)
        };
        color::draw(layers, colr.inside(), glyph, count, ppem, load)
    }

    fn smooth_font(&self) -> Option<&ScalerFont> {
        let postscript = match &self.shapes {
            Outlines::PostScript(shapes) => Some(&**shapes),
            _ => None,
        };
        let size = self.size.width as f32 / 64.0;
        let make = || color::smooth_font(&self.file, &self.face, postscript, size);
        self.smooth.get_or_init(make).as_ref()
    }

    /// `FT_Render_Glyph` with `FT_RENDER_MODE_MONO`
    fn render(&self, slot: Slot, advance: i32) -> Option<Glyph> {
        let (outline, modes) = match slot {
            Slot::Bitmap(bitmap) => {
                return Some(Glyph {
                    width: bitmap.width as i32,
                    height: bitmap.height as i32,
                    left: bitmap.left,
                    top: bitmap.top,
                    advance: (advance, 0),
                    pixels: bitmap.pixels(self.has_color()),
                });
            }
            Slot::Outline(outline, modes) => (outline, modes),
        };
        let (x_ppem, y_ppem) = (self.size.x_ppem, self.size.y_ppem);
        let setting = Setting {
            is_precise: y_ppem < PRECISE_BELOW,
            modes: &modes,
        };
        let picture = raster::render(&outline, setting, (x_ppem, y_ppem))?;
        Some(Glyph {
            width: picture.width as i32,
            height: picture.height as i32,
            pixels: Pixels::Mask(picture.pixels),
            left: picture.left,
            top: picture.top,
            advance: (advance, 0),
        })
    }

    /// `FT_Load_Glyph`: gives also the advance
    fn load(&self, glyph: u32) -> Option<(Slot, i32)> {
        if let Some(bitmap) = self.load_bitmap(glyph) {
            let bitmap = bitmap.ok()?;
            let advance = bitmap.advance;
            return Some((Slot::Bitmap(bitmap), advance));
        }
        match &self.shapes {
            Outlines::None => None,
            Outlines::TrueType(shapes) => {
                let tables = self.face.tables(self.bytes());
                let glyph = shapes.borrow_mut().load(&tables, glyph)?;
                Some((Slot::Outline(glyph.outline, glyph.modes), glyph.advance))
            }
            Outlines::PostScript(shapes) => {
                let outline = shapes.load(glyph)?;
                let advance = self.postscript_advance(shapes, glyph)?;
                Some((Slot::Outline(outline, Vec::new()), advance))
            }
        }
    }

    /// `load_sbit_image` and the lines after it in `TT_Load_Glyph` and `cff_slot_load`. `None` if
    /// the outline counts.
    fn load_bitmap(&self, glyph: u32) -> Option<Result<Bitmap, bitmaps::Failure>> {
        let strike = self.face.strikes.get(self.size.strike?)?;
        let is_postscript = matches!(self.shapes, Outlines::PostScript(_));
        if glyph >= self.face.glyph_count {
            return Some(Err(bitmaps::Failure::Broken));
        }
        let file = self.bytes();
        let (tables, _) = BitmapTables::find(file, &self.face.directory)?;
        let scaled = |value: i64| mul_fix(value, self.size.x_scale) as i32;
        let mut bitmap = match tables.load(strike, glyph, self.face.glyph_count) {
            Ok(bitmap) => bitmap,
            Err(bitmaps::Failure::Missing)
                if !is_postscript && !self.face.is_scalable && self.face.directory.has(b"hmtx") =>
            {
                let (left, width) = self.face.widths(file, glyph);
                let mut empty = Bitmap::default();
                empty.advance = scaled(width.into());
                empty.bearings.0 = scaled(left.into());
                empty
            }
            Err(_) if is_postscript || self.face.is_scalable => return None,
            Err(failure) => return Some(Err(failure)),
        };
        if let Some(glyph) = bitmap.source {
            let width = self.face.widths(file, glyph).1.into();
            let units = self.face.units_per_em.into();
            let advance = mul_div(width, strike.x_ppem.into(), units);
            bitmap.advance = i32::from(advance as u16) * 64;
        }
        if let Outlines::TrueType(shapes) = &self.shapes {
            let header = shapes.borrow().header(&self.face.tables(file), glyph);
            if self.face.bitmaps == Some(bitmaps::Kind::Apple) && header.has_contours {
                let moved = |value: i16, scale| (mul_fix(value.into(), scale) >> 6) as i32;
                bitmap.left += moved(header.left, self.size.x_scale);
                bitmap.top += moved(header.bottom, self.size.y_scale);
            }
            if bitmap.advance == 0 {
                bitmap.advance = scaled(header.advance.into());
            }
        }
        Some(Ok(bitmap))
    }
}

/// For a font of its own, after [`Font::choose_map_for_shaping`]
impl shape::Face for Font {
    fn set_size(&mut self, width: i32, height: i32) -> bool {
        let or_other = |size: i32, other: i32| if size == 0 { other } else { size };
        let (width, height) = (or_other(width, height), or_other(height, width));
        let (width, height) = (width.max(64), height.max(64));
        let size = PixelSize::Exact(width, height);
        self.request(width, height, size).is_some()
    }

    fn last_strike(&self) -> Option<(i32, i32)> {
        let strike = self.face.strikes.last()?;
        Some((i32::from(strike.x_ppem) * 64, i32::from(strike.y_ppem) * 64))
    }

    fn is_symbol(&self) -> bool {
        self.maps.encoding() == Some(Encoding::Symbol)
    }

    fn glyph_index(&self, code: u32) -> u32 {
        self.glyph_index(code)
    }

    fn variant_index(&self, code: u32, selector: u32) -> u32 {
        let cmap = self.face.directory.find(self.bytes(), b"cmap");
        let count = self.face.glyph_count;
        self.maps.variant(cmap.inside(), code, selector, count)
    }

    fn advance(&self, glyph: u32) -> i32 {
        let advance = match self.load_bitmap(glyph) {
            Some(Ok(bitmap)) => Some(bitmap.advance),
            Some(Err(_)) => None,
            None => self.outline_advance(glyph),
        };
        advance.unwrap_or(0)
    }

    fn metrics(&self, glyph: u32) -> Option<Metrics> {
        let (slot, _) = self.load(glyph)?;
        let outline = match slot {
            Slot::Bitmap(bitmap) => {
                return Some(Metrics {
                    bearing_x: bitmap.bearings.0,
                    bearing_y: bitmap.bearings.1,
                    width: bitmap.width as i32 * 64,
                    height: bitmap.height as i32 * 64,
                });
            }
            Slot::Outline(outline, _) => outline,
        };
        Some(Metrics::around(&outline))
    }
}
