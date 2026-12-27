//! Shaping of a line of text: what `FTFont::vShape` of `src/font.cpp` asks HarfBuzz for. The
//! crate `harfrust` does the work; this module does what `hb-ft.cc` does between HarfBuzz and
//! FreeType, and asks the font through [`Face`].
//!
//! Text from right to left comes out in the order in which it is drawn. Text from top to bottom
//! cannot happen: `hb_buffer_guess_segment_properties` only knows the two horizontal directions.
//!
//! What harfrust does in another way than HarfBuzz 15.2:
//!
//! - HarfBuzz checks `GSUB`, `GPOS` and `GDEF` before it uses them, and leaves out a table with
//!   mistakes. harfrust uses what it can read of it (`chandas1-2.ttf`).
//! - It finds pairs in lists that are not sorted (`kalimati.ttf`, `samanata.ttf`).
//! - Hebrew yod with patah becomes U+FB1F, if the font has it and no anchors for Hebrew.

mod functions;
mod tables;

use super::{FileBytes, Metrics};
use functions::{Funcs, Size};
use harfrust::font::{Blob, Font, TableFunction};
use harfrust::{Buffer, GlyphId, ShapeOptions, ShapePlan, ShaperFont, Tag};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use tables::Layout;

/// The `FT_Face` that `hb_ft_font_set_funcs` opens. It is the same font as the one that draws,
/// but it has its own character map and its own size.
///
/// Glyphs are loaded with `FT_LOAD_MONOCHROME | FT_LOAD_TARGET_MONO | FT_LOAD_NO_AUTOHINT`, also
/// in a font with colors.
pub trait Face {
    /// Whether the font has a character map for symbols (`FT_ENCODING_MS_SYMBOL`). Then
    /// `glyph_index` uses the first of them, and else the one that
    /// `FT_Select_Charmap(FT_ENCODING_UNICODE)` finds.
    fn is_symbol(&self) -> bool;

    /// `FT_Get_Char_Index`
    fn glyph_index(&self, code: u32) -> u32;

    /// `FT_Face_GetCharVariantIndex`
    fn variant_index(&self, code: u32, selector: u32) -> u32;

    /// `FT_Set_Char_Size` without a resolution: 64 for each pixel. `false` if the font has no
    /// such size.
    fn set_size(&mut self, width: i32, height: i32) -> bool;

    /// `x_ppem` and `y_ppem` of the last of `available_sizes`
    fn last_strike(&self) -> Option<(i32, i32)>;

    /// `FT_Get_Advance`, but 64 for each pixel: `advance.x` after `FT_Load_Glyph` with
    /// `FT_LOAD_ADVANCE_ONLY`, or 0 if that fails. If the font has bitmaps of this size, it is the
    /// one of the bitmap. Is asked once for each glyph and size.
    fn advance(&self, glyph: u32) -> i32;

    /// `metrics` after `FT_Load_Glyph`: [`Metrics::around`] the hinted outline, or the metrics of
    /// a bitmap of this size. Is only asked for letters with accents in fonts without anchors.
    fn metrics(&self, glyph: u32) -> Option<Metrics>;
}

/// `hb_glyph_info_t` and `hb_glyph_position_t`, 64 for each pixel
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ShapedGlyph {
    /// 0 for a character that the font does not have
    pub glyph: u32,
    /// The character of the text that the glyph comes from, or the first of several
    pub cluster: u32,
    pub advance: (i32, i32),
    pub offset: (i32, i32),
}

/// `hb_font_t` and `hb_buffer_t` of `FTFont`. Keeps what is the same for every text: the tables
/// of the font, a plan for each script and the advance of each glyph.
pub struct Shaper {
    font: Font,
    layout: Layout,
    plans: Vec<ShapePlan>,
    buffer: Buffer,
    size: Size,
    advances: RefCell<HashMap<u32, i32>>,
}

impl Shaper {
    /// `hb_ft_font_create_referenced` and `hb_ft_font_set_funcs`. `index` is `face_index`. Needs
    /// [`Shaper::set_size`] before the first text.
    pub fn new(file: FileBytes, index: u32) -> Self {
        let layout = Layout::new((*file).as_ref(), index);
        let source = TableFunction::new(Arc::new(move |tag: Tag| {
            let part = tables::table(file.clone(), index, &tag.to_be_bytes())?;
            Some(Blob::Shared(Arc::new(part)))
        }));
        Self {
            // Only the bytes of a whole file can be refused
            font: Font::new(source, 0).expect("a font from its tables"),
            layout,
            plans: Vec::new(),
            buffer: Buffer::new(),
            size: Size::default(),
            advances: RefCell::default(),
        }
    }

    /// `hb_ft_font_changed`: `x_scale` and `y_scale` are those of `FT_Size_Metrics` after the
    /// size of the drawing face was set, `units_per_em` is `units_per_EM` of `FT_Face`: 0 for a
    /// font that only has bitmaps.
    pub fn set_size(&mut self, face: &mut dyn Face, units_per_em: u16, x_scale: i32, y_scale: i32) {
        let em = |scale: i32| {
            let product = (i64::from(scale) as u64).wrapping_mul(u64::from(units_per_em));
            (product.wrapping_add(1 << 15) >> 16) as i32
        };
        let size = Size::new(face, em(x_scale), em(y_scale));
        if size != self.size {
            self.advances.get_mut().clear();
        }
        self.size = size;
    }

    /// `FTFont::vShape` up to `hb_buffer_get_glyph_positions`
    pub fn shape(&mut self, face: &dyn Face, text: &[u32]) -> Vec<ShapedGlyph> {
        self.buffer.clear();
        for (index, &code) in text.iter().enumerate() {
            // `hb_utf32_t`
            let is_valid = char::from_u32(code).is_some();
            let code = if is_valid { code } else { 0xFFFD };
            self.buffer.push(code, index as u32);
        }
        self.buffer.guess_segment_properties();
        let (script, direction) = (self.buffer.script(), self.buffer.direction());

        let known = self
            .plans
            .iter()
            .position(|plan| plan.script() == script && plan.direction() == direction);
        let known = known.unwrap_or_else(|| {
            let plan = ShapePlan::new(&self.font, direction, script, None, &[]);
            self.plans.push(plan);
            self.plans.len() - 1
        });

        let funcs = Funcs {
            face,
            size: self.size,
            font_page: face.is_symbol().then_some(self.layout.font_page),
            advances: &self.advances,
        };
        let mut font = ShaperFont::new(&self.font);
        let y_scale = match self.layout.is_accent_fallback(script) {
            true => scale_for_gap(self.size.y_scale, font.units_per_em()),
            false => self.size.y_scale,
        };
        font.set_scale_separate(self.size.x_scale, y_scale);
        font.set_font_funcs(Some(&funcs));

        let options = ShapeOptions::new().plan(Some(&self.plans[known]));
        let result = harfrust::shape(&font, &mut self.buffer, options);
        debug_assert!(result.is_ok());

        let infos = self.buffer.glyph_infos().iter();
        let glyphs = infos.zip(self.buffer.glyph_positions());
        glyphs
            .map(|(info, position)| {
                let code = text.get(info.cluster as usize).copied().unwrap_or(0);
                let correction = space_correction(&font, code, info.glyph_id, self.size.x_scale);
                ShapedGlyph {
                    glyph: info.glyph_id,
                    cluster: info.cluster,
                    advance: (
                        position.x_advance.wrapping_add(correction),
                        position.y_advance,
                    ),
                    offset: (position.x_offset, position.y_offset),
                }
            })
            .collect()
    }
}

/// `_hb_ot_shape_fallback_spaces`: a space that the font does not have gets a part of the em as its
/// width. harfrust computes this part in whole units of the font, which can be 1/64 pixel more or
/// less than in HarfBuzz.
fn space_correction(font: &ShaperFont, code: u32, glyph: u32, x_scale: i32) -> i32 {
    // The width is `part / whole` of the em
    let (part, whole) = match code {
        0x2000 | 0x2002 => (1, 2),
        0x2004 => (1, 3),
        0x2005 => (1, 4),
        0x2009 => (1, 5),
        0x2006 => (1, 6),
        0x200A => (1, 16),
        0x205F => (4, 18),
        _ => return 0,
    };
    let is_replaced =
        font.nominal_glyph(code).is_none() && font.nominal_glyph(0x20) == Some(GlyphId::new(glyph));
    if !is_replaced {
        return 0;
    }
    let width = |em: i32| match part {
        1 => ((i64::from(em) + whole / 2) / whole) as i32,
        _ => (i64::from(em) * part / whole) as i32,
    };
    let units = width(font.units_per_em().into());
    width(x_scale).wrapping_sub(font.scale().scale_x(units))
}

/// HarfBuzz leaves `y_scale / 16` between a letter and an accent that it places by itself, and
/// harfrust takes a sixteenth of the em in whole units of the font, which can be 1/64 pixel less.
/// This is the scale with which both are the same. In a font without anchors nothing else depends
/// on it.
fn scale_for_gap(y_scale: i32, units_per_em: u16) -> i32 {
    let (gap, em) = (i64::from(y_scale / 16), i64::from(units_per_em));
    let units = em / 16;
    match units {
        0 => y_scale,
        _ => ((gap * em + units / 2) / units) as i32,
    }
}

#[cfg(test)]
pub(crate) mod tests;
