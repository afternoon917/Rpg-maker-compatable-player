//! PostScript outlines, part 2: the glyphs of `CFF ` and `CFF2` at a size (`cff_slot_load`). The
//! crate skrifa runs their programs and moves them to the pixels as the Adobe engine of FreeType
//! does.

use super::FileBytes;
use super::cff::Programs;
use super::read::u16_at;
use super::shapes::{self, to_grid};
use crate::fontfile::Outline;
use crate::fontfile::truetype::math::{mul_fix, round};
use skrifa::font::glyph::outline::OutlineGlyph;
use skrifa::raw::ps::cff::CffFontRef;
use skrifa::raw::ps::{FontMatrix, Transform};
use skrifa::raw::types::Fixed;
use skrifa::{GlyphId, HintOptions, RasterTarget, ScalerFont};
use std::ops::Range;

/// FreeType does not hint larger glyphs (`cf2_checkTransform`).
const HIGHEST_HINTED_SIZE: f32 = 2000.0;

/// `CFF_Face`, as far as it is about outlines
pub struct PostScript {
    scaler: ScalerFont,
    file: FileBytes,
    /// Where the table is in the file
    table: Range<usize>,
    programs: Programs,
}

impl PostScript {
    /// `outlines` and `head` are where these tables are in the file.
    pub fn open(
        file: &FileBytes,
        table: Range<usize>,
        programs: Programs,
        head: Range<usize>,
        glyph_count: u32,
    ) -> Option<Self> {
        let count = glyph_count.min(0xffff) as u16;
        let limits = [[0, 0], [0x50, 0], count.to_be_bytes()].concat();
        let tag = if programs.is_cff2 { *b"CFF2" } else { *b"CFF " };
        let bytes = (**file).as_ref();
        let changed = without_matrix(
            bytes.get(table.clone())?,
            bytes.get(head.clone())?,
            &programs,
        );
        let outlines = changed.is_none().then(|| (tag, table.clone()));
        let tables = outlines.into_iter().chain([(*b"head", head)]);
        let changed = changed.map(|table| (tag, table));
        let made = changed.into_iter().chain([(*b"maxp", limits)]);
        let font = shapes::font(file, tables, made)?;
        Some(Self {
            scaler: ScalerFont::unhinted(font, None),
            file: file.clone(),
            table,
            programs,
        })
    }

    fn is_empty(&self, glyph: u32) -> bool {
        let table = (*self.file).as_ref().get(self.table.clone());
        table.is_some_and(|table| self.programs.is_empty(table, glyph))
    }

    /// The font at a size for pictures with shades of gray
    pub fn smooth(&self, size: f32) -> ScalerFont {
        let font = self.scaler.font().clone();
        ScalerFont::hinted(font, size, HintOptions::interpreter())
    }

    /// `cff_size_request`: `size` in pixels for each em
    pub fn set_size(&mut self, size: f32) {
        let font = self.scaler.font().clone();
        if size > HIGHEST_HINTED_SIZE {
            self.scaler = ScalerFont::unhinted(font, Some(size));
        } else {
            let options = HintOptions::interpreter().with_target(RasterTarget::Mono);
            self.scaler.reconfigure(font, size, options);
        }
    }

    /// The shape of a glyph. `None` if its program has mistakes.
    pub fn load(&self, glyph: u32) -> Option<Outline> {
        let mut outline = if self.is_empty(glyph) {
            Outline::default()
        } else {
            shapes::load(&self.scaler, glyph)?.outline
        };
        // Neither `FT_OUTLINE_IGNORE_DROPOUTS` nor `FT_OUTLINE_INCLUDE_STUBS`
        outline.drop_out = Some(1);
        Some(outline)
    }

    /// `horiAdvance`, 64 for each pixel. `width` is in font units, or `None` for the one that the
    /// glyph's program gives. Of the program only the start is run (`FT_LOAD_ADVANCE_ONLY`).
    /// `size` is that of a line, in pixels for each em.
    pub fn advance(&self, glyph: u32, width: Option<u16>, size: f32) -> Option<i64> {
        let id = GlyphId::new(glyph);
        let outlines = self.scaler.font().outline_glyphs();
        let Some(OutlineGlyph::Cff(glyph)) = outlines.get(id) else {
            return None;
        };
        let (cff, part) = (glyph.cff_font(), glyph.subfont());
        let coordinates = glyph.normalized_coords();
        let own = cff.advance(part, id, coordinates, Some(size));
        if own.is_err() && !self.is_empty(id.to_u32()) {
            return None;
        }
        let advance = match width {
            Some(width) => scaled_advance(&cff.transform(part, Some(size)), width),
            None => to_grid(own.ok().flatten().unwrap_or(0.0)).into(),
        };
        Some(round(advance))
    }
}

/// `font_matrix` and `font_offset` in `cff_slot_load`
fn scaled_advance(transform: &Transform, width: u16) -> i64 {
    let value = |value: Fixed| i64::from(value.to_bits());
    let mut width = i64::from(width);
    if transform.matrix.xx != Fixed::ONE {
        width = mul_fix(width, value(transform.matrix.xx));
    }
    width += value(transform.matrix.dx);
    mul_fix(width, transform.scale.map_or(0, value))
}

/// The table without its `FontMatrix`, if it does nothing but contradict `unitsPerEm` of `head`.
/// FreeType then believes `head`, but the crate would scale the glyphs.
fn without_matrix(table: &[u8], head: &[u8], programs: &Programs) -> Option<Vec<u8>> {
    const STROKE_WIDTH: u8 = 8;
    let at = programs.matrix?;
    let units = u16_at(head, 18)?.into();
    let cff = CffFontRef::new(table, 0, Some(units)).ok()?;
    let transform = cff.transform(&cff.subfont(0, &[]).ok()?, Some(16.0));
    let is_scale = transform.matrix == FontMatrix::IDENTITY;
    if !is_scale || transform.scale == Some(Transform::compute_scale(16.0, units)) {
        return None;
    }
    let mut table = table.to_vec();
    *table.get_mut(at)? = STROKE_WIDTH;
    Some(table)
}
