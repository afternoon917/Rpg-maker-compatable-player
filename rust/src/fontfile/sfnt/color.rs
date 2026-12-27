//! Glyphs made of layers, each with one color: the tables `COLR` and `CPAL` (`ttcolr.c`,
//! `ttcpal.c`, `FT_Render_Glyph_Internal`). FreeType draws only those of version 0; for the
//! gradients of version 1 a program has to do it, and `FTFont` does not.
//!
//! Also the table `SVG `: `FTFont` stops where a glyph has such a picture.

use super::face::Face;
use super::postscript::PostScript;
use super::read::{search, size_at, u16_at};
use super::shapes::{self, Shape};
use super::{FileBytes, woff};
use crate::fontfile::raster::Picture;
use crate::fontfile::{Glyph, Pixels, smooth};
use skrifa::{HintOptions, ScalerFont};
use std::cmp::Ordering;

/// B, G, R and A. Alpha is not yet multiplied into the others.
type Color = [u8; 4];

/// `Colr` and `Cpal`
pub struct Layers {
    colors: Vec<Color>,
    /// The color of the text
    text: Color,
    /// Where the glyphs with layers and the layers are in `COLR`, and how many
    glyphs: (usize, usize),
    layers: (usize, usize),
}

impl Layers {
    /// `tt_face_load_cpal`, `tt_face_load_colr`
    pub fn read(colr: &[u8], cpal: &[u8], is_variable: bool) -> Option<Self> {
        let (colors, text) = palette(cpal)?;
        let field = |at| u16_at(colr, at).map(usize::from);
        let version = field(0)?;
        let list = |start: usize, count: usize, size: usize| {
            let space = colr.len().checked_sub(start).filter(|&space| space > 0)?;
            (space / size >= count).then_some((start, count))
        };
        let glyphs = list(size_at(colr, 4)?, field(2)?, 6)?;
        let layers = list(size_at(colr, 8)?, field(12)?, 4)?;
        match version {
            0 => (),
            1 => check_gradients(colr, is_variable)?,
            _ => return None,
        }
        Some(Self {
            colors,
            text,
            glyphs,
            layers,
        })
    }

    /// `tt_face_get_colr_layer`: the glyphs that lie one over the other. Empty if there are none.
    fn of_glyph(&self, colr: &[u8], glyph: u32, glyph_count: u32) -> Vec<(u32, Color)> {
        let (start, count) = self.glyphs;
        let list = colr.get(start..start + 6 * count).unwrap_or_default();
        let field = |at| u16_at(list, at).map_or(0, usize::from);
        // `find_base_glyph_record`
        let order = |at| field(6 * at).cmp(&(glyph as usize));
        let Some(at) = search(count, 0, order) else {
            return Vec::new();
        };
        let (first, count) = (field(6 * at + 2), field(6 * at + 4));
        if first + count > self.layers.1 {
            return Vec::new();
        }
        let start = self.layers.0 + 4 * first;
        let layers = colr.get(start..start + 4 * count).unwrap_or_default();
        let layers = layers.chunks_exact(4).map_while(|layer| {
            let glyph = u32::from(u16_at(layer, 0)?);
            let color = match u16_at(layer, 2)? {
                0xffff => self.text,
                color => *self.colors.get(usize::from(color))?,
            };
            (glyph < glyph_count).then_some((glyph, color))
        });
        layers.collect()
    }
}

/// `tt_face_load_cpal`, `tt_face_palette_set`: the first palette, and the color for text on it
fn palette(cpal: &[u8]) -> Option<(Vec<Color>, Color)> {
    let field = |at| u16_at(cpal, at).map(usize::from);
    let (version, entries, palettes, count) = (field(0)?, field(2)?, field(4)?, field(6)?);
    let start = size_at(cpal, 8)?;
    let space = cpal.len().checked_sub(start).filter(|&space| space > 0)?;
    let end = 12 + 2 * palettes;
    if version > 1 || end > cpal.len() || 4 * count > space || entries > count || palettes == 0 {
        return None;
    }
    let mut is_dark = false;
    if version == 1 {
        let is_inside = |at: usize, entries: usize| {
            let start = size_at(cpal, end + at)?;
            let space = cpal.len().checked_sub(start)?;
            (start == 0 || (space > 0 && 2 * entries <= space)).then_some(start)
        };
        let kinds = is_inside(0, palettes)?;
        is_inside(4, palettes)?;
        is_inside(8, entries)?;
        // `FT_PALETTE_FOR_DARK_BACKGROUND`. The type has 32 bits, but FreeType reads 16.
        is_dark = kinds != 0 && field(kinds)? & 2 != 0;
    }
    let first = field(12)?;
    if first + entries > count {
        return None;
    }
    let colors = cpal.get(start + 4 * first..)?.as_chunks::<4>().0;
    let text = if is_dark { [255; 4] } else { [0, 0, 0, 255] };
    Some((colors.get(..entries)?.to_vec(), text))
}

/// The checks for version 1. FreeType refuses the table also if the list of variations has
/// mistakes; that is not checked here.
fn check_gradients(colr: &[u8], is_variable: bool) -> Option<()> {
    let size = colr.len();
    let field = |at| size_at(colr, at);
    let glyphs = field(14).filter(|&start| start < size - 4)?;
    if (size - glyphs - 4) / 6 < field(glyphs)? {
        return None;
    }
    let layers = field(18).filter(|&start| start < size)?;
    if layers != 0 && (layers >= size - 4 || (size - layers) / 4 < field(layers)?) {
        return None;
    }
    let is_inside = |at| field(at).is_some_and(|start| start < size);
    let is_good = is_inside(22) && (!is_variable || (is_inside(26) && is_inside(30)));
    (size >= 34 && is_good).then_some(())
}

/// The font at a size for pictures with shades of gray (`FT_LOAD_TARGET_NORMAL`)
pub fn smooth_font(
    file: &FileBytes,
    face: &Face,
    postscript: Option<&PostScript>,
    size: f32,
) -> Option<ScalerFont> {
    if let Some(postscript) = postscript {
        return Some(postscript.smooth(size));
    }
    let tags = [
        b"maxp", b"hmtx", b"glyf", b"loca", b"cvt ", b"fpgm", b"prep", b"post", b"cmap", b"name",
        b"hdmx", b"gasp", b"vhea", b"vmtx", b"OS/2",
    ];
    let bytes = (**file).as_ref();
    let ranges = tags.map(|tag| Some((*tag, face.directory.range(bytes, tag)?)));
    // FreeType reads these two also if they are too short in the directory.
    let start = |tag, length| {
        let table = face.directory.find(bytes, tag).bytes;
        table.get(..length).map(<[u8]>::to_vec)
    };
    let hhea = start(b"hhea", 36)?;
    // For FreeType every number but 0 means the long format of `loca`, for the crate only 1.
    let mut head = start(b"head", 54)?;
    head[51] = u8::from(head[50..52] != [0, 0]);
    head[50] = 0;
    let made = [(*b"head", head), (*b"hhea", hhea)];
    let font = shapes::font(file, ranges.into_iter().flatten(), made)?;
    // The rule in `FT_Load_Glyph` for the automatic hinter
    let length = |tag| face.directory.find(bytes, tag).inside().len();
    let options = if length(b"fpgm") == 0 && length(b"prep") <= 7 {
        HintOptions::auto()
    } else {
        HintOptions::interpreter()
    };
    Some(ScalerFont::hinted(font, size, options))
}

/// The part of `FT_Render_Glyph_Internal` about layers. `None` if the glyph has no layers or if
/// one of them has mistakes: then its own outline counts.
pub fn draw(
    layers: &Layers,
    colr: &[u8],
    glyph: u32,
    glyph_count: u32,
    ppem: (u16, u16),
    load: impl Fn(u32) -> Option<Shape>,
) -> Option<Glyph> {
    let list = layers.of_glyph(colr, glyph, glyph_count);
    let base = (!list.is_empty()).then(|| load(glyph))??;
    let mut canvas = Canvas::default();
    for (glyph, color) in list {
        let shape = load(glyph)?;
        let picture = smooth::render(&shape.outline, shape.has_overlaps, ppem)?;
        canvas.blend(&picture, color)?;
    }
    Some(Glyph {
        width: canvas.right - canvas.left,
        height: canvas.top - canvas.bottom,
        pixels: Pixels::Color(canvas.pixels),
        left: canvas.left,
        top: canvas.top,
        advance: (base.advance, 0),
    })
}

/// The picture so far
#[derive(Default)]
struct Canvas {
    left: i32,
    bottom: i32,
    right: i32,
    top: i32,
    pixels: Vec<u8>,
}

impl Canvas {
    /// Where a line begins in `pixels`
    fn row_of(&self, y: i32) -> usize {
        (self.top - y) as usize * (self.right - self.left) as usize * 4
    }

    /// `tt_face_colr_blend_layer`. `None` if the layers are so far from each other that the picture
    /// would be too large; FreeType has a limit, too, but one of 2 GB.
    fn blend(&mut self, layer: &Picture, [b, g, r, a]: Color) -> Option<()> {
        let mut all = Self {
            left: layer.left,
            bottom: layer.top - layer.height as i32,
            right: layer.left + layer.width as i32,
            top: layer.top,
            pixels: Vec::new(),
        };
        if !self.pixels.is_empty() {
            all.left = all.left.min(self.left);
            all.bottom = all.bottom.min(self.bottom);
            all.right = all.right.max(self.right);
            all.top = all.top.max(self.top);
        }
        let size = i64::from(all.right - all.left) * i64::from(all.top - all.bottom);
        if size > smooth::LARGEST as i64 {
            return None;
        }
        all.pixels = vec![0; all.row_of(all.bottom)];
        if !self.pixels.is_empty() {
            let old = self
                .pixels
                .chunks_exact((self.right - self.left) as usize * 4);
            let start = all.row_of(self.top) + (self.left - all.left) as usize * 4;
            let new = all.pixels[start..].chunks_mut((all.right - all.left) as usize * 4);
            for (new, old) in new.zip(old) {
                new[..old.len()].copy_from_slice(old);
            }
        }
        *self = all;
        if layer.pixels.is_empty() {
            return Some(());
        }
        let start = self.row_of(layer.top) + (layer.left - self.left) as usize * 4;
        let rows = self.pixels[start..].chunks_mut((self.right - self.left) as usize * 4);
        for (row, shades) in rows.zip(layer.pixels.chunks_exact(layer.width)) {
            for (pixel, &shade) in row.as_chunks_mut::<4>().0.iter_mut().zip(shades) {
                let alpha = u32::from(a) * u32::from(shade) / 255;
                let colors = [b, g, r, 255].map(|color| u32::from(color) * alpha / 255);
                for (pixel, color) in pixel.iter_mut().zip(colors) {
                    *pixel = (u32::from(*pixel) * (255 - alpha) / 255 + color) as u8;
                }
            }
        }
        Some(())
    }
}

/// `MAX_SVG_SIZE`
const MAX_DRAWING: u32 = 1 << 26;

/// `tt_face_load_svg`: where the list of pictures is
pub fn drawings(svg: &[u8]) -> Option<usize> {
    let start = size_at(svg, 2)?;
    let is_inside = start >= 10 && start <= svg.len().checked_sub(14)?;
    let count = usize::from(u16_at(svg, start).filter(|_| is_inside)?);
    (svg.len() >= 24 && start + 2 + 12 * count <= svg.len()).then_some(start)
}

/// `tt_face_load_svg_doc`: if there is a picture for the glyph. `start` is from [`drawings`].
pub fn has_drawing(svg: &[u8], start: usize, glyph: u32) -> bool {
    drawing(svg.get(start..).unwrap_or_default(), glyph).is_some()
}

fn drawing(list: &[u8], glyph: u32) -> Option<()> {
    let count = usize::from(u16_at(list, 0)?);
    let glyphs = |entry: usize| {
        let field = |at| u16_at(list, 2 + 12 * entry + at).map_or(0, u32::from);
        (field(0), field(2))
    };
    // `compare_svg_doc`
    let order = |entry| match glyphs(entry) {
        (first, _) if glyph < first => Ordering::Greater,
        (_, last) if glyph > last => Ordering::Less,
        _ => Ordering::Equal,
    };
    if order(0) == Ordering::Greater || order(count.checked_sub(1)?) == Ordering::Less {
        return None;
    }
    let entry = 2 + 12 * search(count, 1, order)?;
    let (start, length) = (size_at(list, entry + 4)?, size_at(list, entry + 8)?);
    let bytes = list.get(start..)?.get(..length)?;
    if length > 6 && bytes.starts_with(&[0x1f, 0x8b, 8]) {
        let size = u32::from_le_bytes(*bytes.last_chunk()?);
        if size >= MAX_DRAWING || !woff::is_gzip(bytes, size) {
            return None;
        }
    }
    Some(())
}
