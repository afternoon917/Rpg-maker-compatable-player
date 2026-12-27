//! What `hb-ft.cc` does between HarfBuzz and FreeType

use super::Face;
use harfrust::{FontFuncs, GlyphExtents, GlyphId, ShaperFont};
use std::cell::RefCell;
use std::collections::HashMap;

/// What depends on the size of the font
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Size {
    /// `hb_font_set_scale`: how large the em is, 64 for each pixel
    pub x_scale: i32,
    pub y_scale: i32,
    /// `x_mult` and `y_mult` of `hb-ft.cc`
    x_mult: f32,
    y_mult: f32,
    /// `xx` of `FT_Set_Transform`, 65536 for 1
    transform: Option<i32>,
}

impl Size {
    /// `_hb_ft_hb_font_changed`
    pub fn new(face: &mut dyn Face, x_scale: i32, y_scale: i32) -> Self {
        let sign = |scale: i32| if scale < 0 { -1.0 } else { 1.0 };
        let (mut x_mult, mut y_mult) = (sign(x_scale), sign(y_scale));
        if !face.set_size(x_scale.wrapping_abs(), y_scale.wrapping_abs())
            && let Some((x_ppem, y_ppem)) = face.last_strike()
        {
            face.set_size(x_ppem, y_ppem);
            x_mult = x_scale as f32 / x_ppem as f32;
            y_mult = y_scale as f32 / y_ppem as f32;
        }

        let mut transform = None;
        if x_mult != 1.0 || y_mult != 1.0 {
            let mut matrix = [x_mult, y_mult].map(|mult| (mult * 65536.0).round() as i32);
            if !is_regular(matrix) {
                // `FT_Set_Transform` does nothing then. This is so for each font without outlines.
                matrix = [65536; 2];
            }
            let [xx, yy] = matrix;
            transform = Some(xx);
            // `hb_ft_get_glyph_h_advances`, `hb_ft_get_glyph_extents`
            let length = |part: i32| (part as f32 * part as f32).sqrt() / 65536.0;
            x_mult = length(xx) * sign(x_scale);
            y_mult = length(yy) * sign(y_scale);
        }
        Self {
            x_scale,
            y_scale,
            x_mult,
            y_mult,
            transform,
        }
    }
}

/// The functions of `hb-ft.cc`
pub struct Funcs<'a> {
    pub face: &'a dyn Face,
    pub size: Size,
    /// Only for a font for symbols
    pub font_page: Option<u16>,
    pub advances: &'a RefCell<HashMap<u32, i32>>,
}

impl FontFuncs for Funcs<'_> {
    /// `hb_ft_get_nominal_glyph`
    fn nominal_glyph(&self, font: &ShaperFont, code: u32) -> Option<GlyphId> {
        let mut glyph = self.face.glyph_index(code);
        if glyph == 0 {
            match self.font_page {
                // Most fonts for symbols have them at U+F000 to U+F0FF
                Some(0) if code <= 0xFF => glyph = self.face.glyph_index(0xF000 + code),
                // Old Arabic fonts
                Some(0xB200 | 0xB300) => return font.default_nominal_glyph(code),
                _ => (),
            }
        }
        (glyph != 0).then_some(GlyphId::new(glyph))
    }

    /// `hb_ft_get_variation_glyph`
    fn variation_glyph(&self, _: &ShaperFont, code: u32, selector: u32) -> Option<GlyphId> {
        let glyph = self.face.variant_index(code, selector);
        (glyph != 0).then_some(GlyphId::new(glyph))
    }

    /// `hb_ft_get_glyph_h_advances`
    fn glyph_h_advance(&self, _: &ShaperFont, glyph: GlyphId) -> i32 {
        let glyph = glyph.to_u32();
        if let Some(&advance) = self.advances.borrow().get(&glyph) {
            return advance;
        }
        let mut advance = i64::from(self.face.advance(glyph));
        if let Some(xx) = self.size.transform {
            advance = multiply_fixed(advance, i64::from(xx));
        }
        let advance = (advance * 1024).unsigned_abs() as f64;
        let scaled = (advance * f64::from(self.size.x_mult) + 512.0).trunc() / 1024.0;
        let advance = scaled.floor() as i32;
        self.advances.borrow_mut().insert(glyph, advance);
        advance
    }

    /// `hb_ft_get_glyph_extents`. Is only asked for accents in a font without `GPOS`. For a glyph
    /// with layers in several colors HarfBuzz takes the box around all layers, here it is the
    /// box of the glyph without colors.
    fn glyph_extents(&self, _: &ShaperFont, glyph: GlyphId) -> Option<GlyphExtents> {
        let metrics = self.face.metrics(glyph.to_u32())?;
        let Size { x_mult, y_mult, .. } = self.size;
        let left = x_mult * metrics.bearing_x as f32;
        let top = y_mult * metrics.bearing_y as f32;
        let right = left + x_mult * metrics.width as f32;
        let bottom = top - y_mult * metrics.height as f32;
        let [left, top, right, bottom] = [left, top, right, bottom].map(|x| f64::from(x.round()));
        Some(GlyphExtents {
            x_bearing: left as i32,
            y_bearing: top as i32,
            width: (right - left) as i32,
            height: (bottom - top) as i32,
        })
    }
}

/// `FT_Matrix_Check` for a matrix without `xy` and `yx`
fn is_regular(matrix: [i32; 2]) -> bool {
    let largest = matrix[0].unsigned_abs() | matrix[1].unsigned_abs();
    if largest == 0 || largest > i32::MAX as u32 {
        return false;
    }
    let shift = largest.ilog2().saturating_sub(30);
    let [xx, yy] = matrix.map(|part| i64::from(part >> shift));
    (xx * yy).abs() > (xx * xx + yy * yy) / 32
}

/// `FT_MulFix`
fn multiply_fixed(value: i64, factor: i64) -> i64 {
    let product = value * factor;
    (product + 0x8000 + (product >> 63)) >> 16
}
