//! A font from a file in one size: what `FTFont` of `src/font.cpp` does with FreeType and
//! HarfBuzz.

use std::sync::Arc;

use super::shape::{self, Shaper};
use super::truetype::math::{mul_div, mul_fix};
use super::{Glyph, Refused, StrikeSize, Strikes, bdf, fnt, sfnt};

/// `FTFont`
pub struct Face {
    driver: Driver,
    /// Which font of the file it is
    index: u32,
    /// `baseline_offset`: from the top of a line to the baseline
    baseline: i32,
    /// `rm2000_workaround`: every glyph takes 6 pixels.
    is_narrow: bool,
    /// `hb_font`, made for the first text
    shaping: Option<Shaping>,
}

/// `FT_Face`
enum Driver {
    OpenType(Box<sfnt::Font>),
    Strikes(Box<dyn Strikes>),
}

/// The second `FT_Face` of the font, which HarfBuzz asks
struct Shaping {
    font: sfnt::Font,
    shaper: Shaper,
    /// If it has the size of the other one
    is_sized: bool,
}

/// A glyph with its place in a line
pub struct Placed {
    pub glyph: Glyph,
    /// Pixels up to the next glyph
    pub advance: i32,
    /// From the upper left corner of the line to that of the glyph, `y` upwards
    pub offset: (i32, i32),
}

/// `ShapeRet`: a glyph of a text that was shaped
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaped {
    /// The number of a glyph, or a character that the font does not have
    pub code: u32,
    pub is_missing: bool,
    pub advance: i32,
    pub offset_x: i32,
}

/// `FT_New_Memory_Face`: asks the drivers in the order of FreeType.
fn open_driver(file: &Arc<[u8]>, index: u32) -> Option<Driver> {
    if let Some(font) = sfnt::Font::open(Arc::new(file.clone()), index) {
        return Some(Driver::OpenType(Box::new(font)));
    }
    match fnt::open(file, index) {
        Ok(font) => return Some(Driver::Strikes(Box::new(font))),
        Err(Refused::Broken) => return None,
        Err(Refused::UnknownFormat) => {}
    }
    let font = bdf::open(file, index).ok()?;
    Some(Driver::Strikes(Box::new(font)))
}

/// `IsBetterFontSize`: the next smaller height, or else the smallest one
fn is_better(candidate: i32, best: i32, wanted: i32) -> bool {
    if best < 0 {
        return true;
    }
    match (candidate <= wanted, best <= wanted) {
        (true, true) => candidate > best,
        (false, false) => candidate < best,
        (fits, _) => fits,
    }
}

/// The best one of `sizes`, better than `best`. Its place and its height.
fn best_size(
    sizes: impl Iterator<Item = StrikeSize>,
    mut best: i32,
    wanted: i32,
) -> Option<(usize, i32)> {
    let mut found = None;
    for (at, size) in sizes.enumerate() {
        if is_better(size.height, best, wanted) {
            best = size.height;
            found = Some((at, best));
        }
    }
    found
}

/// Whole pixels, a half away from zero
fn round(value: i32) -> i32 {
    (f64::from(value) / 64.0).round() as i32
}

impl Driver {
    fn faces(&self) -> u32 {
        match self {
            Self::OpenType(font) => font.face_count(),
            Self::Strikes(font) => font.faces(),
        }
    }

    fn family_name(&self) -> &str {
        match self {
            Self::OpenType(font) => font.family_name(),
            Self::Strikes(font) => font.family_name(),
        }
    }

    fn glyph_index(&self, code: u32) -> u32 {
        match self {
            Self::OpenType(font) => font.glyph_index(code),
            Self::Strikes(font) => font.glyph_index(code),
        }
    }

    /// If it only has bitmaps of one color
    fn has_only_strikes(&self) -> bool {
        match self {
            Self::OpenType(font) => !font.has_color() && !font.is_scalable(),
            Self::Strikes(_) => true,
        }
    }

    fn best_size(&self, best: i32, wanted: i32) -> Option<(usize, i32)> {
        match self {
            Self::OpenType(font) => best_size(font.sizes(), best, wanted),
            Self::Strikes(font) => best_size(font.sizes().iter().copied(), best, wanted),
        }
    }

    /// `FTFont::SetSize`: gives `baseline_offset`.
    fn set_size(&mut self, mut size: i32) -> i32 {
        let best = self.best_size(-1, size).map(|(at, _)| at);
        let baseline = match self {
            Self::Strikes(font) => {
                let metrics = font.select(best.unwrap_or(0));
                metrics.map_or(0, |metrics| metrics.ascender / 64)
            }
            Self::OpenType(font) if font.is_scalable() && !font.has_color() => {
                // In fonts for Windows the size is the height of a line
                let height = font.windows_height();
                if let Some((ascent, descent)) = height {
                    let (em, units) = (font.units_per_em().into(), i64::from(ascent + descent));
                    let mut pixels = mul_div(em, size.into(), units) as i32;
                    if mul_div(units, pixels.into(), em) > size.into() {
                        pixels = pixels.wrapping_sub(1);
                    }
                    size = pixels.max(1);
                }
                font.set_pixel_size(size as u32);
                match height {
                    Some((ascent @ 1.., _)) => {
                        (mul_fix(ascent.into(), font.scales().1) / 64) as i32
                    }
                    _ => font.size_metrics().ascender / 64,
                }
            }
            Self::OpenType(font) => {
                match best {
                    Some(best) => font.select(best),
                    None => font.set_pixel_size(size as u32),
                };
                font.size_metrics().ascender / 64
            }
        };
        match baseline {
            // The font has no usable one
            0 => (f64::from(size) * (10.0 / 12.0)) as i32,
            _ => baseline,
        }
    }

    /// 64 for each pixel, `None` if the glyph is damaged
    fn advance(&self, glyph: u32) -> Option<i32> {
        match self {
            Self::OpenType(font) => font.loaded_advance(glyph),
            Self::Strikes(font) => Some(font.glyph(glyph)?.advance.0),
        }
    }

    /// `FT_HAS_COLOR`
    fn has_color(&self) -> bool {
        matches!(self, Self::OpenType(font) if font.has_color())
    }

    fn glyph(&self, glyph: u32) -> Option<Glyph> {
        match self {
            Self::OpenType(font) => font.glyph(glyph).ok(),
            Self::Strikes(font) => font.glyph(glyph),
        }
    }
}

impl Face {
    /// The constructor of `FTFont`. `size` is the height of a line in pixels. A file with several
    /// fonts of bitmaps gives the one with the best size.
    pub fn open(file: &Arc<[u8]>, size: i32) -> Option<Self> {
        let mut found = (open_driver(file, 0)?, 0);
        let count = found.0.faces();
        if count > 1 && found.0.has_only_strikes() {
            let (mut best, mut best_height) = (None, -1);
            for index in 0..count {
                let Some(driver) = open_driver(file, index) else {
                    continue;
                };
                if let Some((_, height)) = driver.best_size(best_height, size) {
                    best_height = height;
                    best = Some((driver, index));
                }
            }
            found = best?;
        }
        let (driver, index) = found;
        let mut face = Self {
            driver,
            index,
            baseline: 0,
            is_narrow: false,
            shaping: None,
        };
        face.set_size(size);
        face.is_narrow = face.is_rm2000();
        Some(face)
    }

    /// Whether this is the font `RM2000` or `RMG2000`, where all widths are wrong, or one that
    /// was made from it.
    /// The original crashes here if the font has no name.
    fn is_rm2000(&self) -> bool {
        const WIDTHS: [(char, i32); 4] = [('h', 6), ('l', 4), ('I', 15), (' ', 15)];
        if matches!(self.driver.family_name(), "RM2000" | "RMG2000") {
            return true;
        }
        let has_width = |(character, width): &(char, i32)| {
            let glyph = self.glyph_index((*character).into());
            glyph != 0 && self.advance(glyph) == Some(*width)
        };
        let is_fnt =
            matches!(&self.driver, Driver::Strikes(font) if font.format() == "Windows FNT");
        is_fnt && WIDTHS.iter().all(has_width)
    }

    /// `SetSize`
    pub fn set_size(&mut self, size: i32) {
        self.baseline = self.driver.set_size(size);
        if let Some(shaping) = &mut self.shaping {
            shaping.is_sized = false;
        }
    }

    /// The original ends the game if a glyph of such a font is damaged.
    pub fn has_color(&self) -> bool {
        self.driver.has_color()
    }

    /// 0 for a character that the font does not have
    pub fn glyph_index(&self, code: u32) -> u32 {
        self.driver.glyph_index(code)
    }

    /// Pixels that a glyph takes, `None` if it is damaged
    pub fn advance(&self, glyph: u32) -> Option<i32> {
        Some(self.pixels(self.driver.advance(glyph)?))
    }

    fn pixels(&self, advance: i32) -> i32 {
        if self.is_narrow { 6 } else { round(advance) }
    }

    /// `vRenderShaped`, `None` if the glyph is damaged
    pub fn render(&self, glyph: u32) -> Option<Placed> {
        let glyph = self.driver.glyph(glyph)?;
        Some(Placed {
            advance: self.pixels(glyph.advance.0),
            offset: (glyph.left, glyph.top.wrapping_sub(self.baseline)),
            glyph,
        })
    }

    /// `CanShape`
    pub fn can_shape(&self) -> bool {
        matches!(self.driver, Driver::OpenType(_))
    }

    /// `vShape`. The advance of what the font does not have is 0.
    pub fn shape(&mut self, text: &[u32]) -> Vec<Shaped> {
        let Some(shaping) = self.shaping() else {
            return Vec::new();
        };
        let mut offset_x = 0;
        let mut shaped = |glyph: shape::ShapedGlyph| {
            if glyph.glyph == 0 {
                return Shaped {
                    code: text[glyph.cluster as usize],
                    is_missing: true,
                    advance: 0,
                    // Sic: that of the glyph before
                    offset_x,
                };
            }
            offset_x = round(glyph.offset.0);
            Shaped {
                code: glyph.glyph,
                is_missing: false,
                advance: round(glyph.advance.0),
                offset_x,
            }
        };
        let glyphs = shaping.shaper.shape(&shaping.font, text);
        glyphs.into_iter().map(&mut shaped).collect()
    }

    /// `hb_ft_font_create_referenced`, also after another size was set
    fn shaping(&mut self) -> Option<&mut Shaping> {
        let Driver::OpenType(drawing) = &self.driver else {
            return None;
        };
        if self.shaping.is_none() {
            let mut font = sfnt::Font::open(drawing.file().clone(), self.index)?;
            font.choose_map_for_shaping();
            self.shaping = Some(Shaping {
                shaper: Shaper::new(font.file().clone(), self.index),
                font,
                is_sized: false,
            });
        }
        let shaping = self.shaping.as_mut()?;
        if !shaping.is_sized {
            // FreeType has no units for a font that only has bitmaps.
            let units = match drawing.is_scalable() {
                true => drawing.units_per_em(),
                false => 0,
            };
            let (x_scale, y_scale) = drawing.scales();
            let (x_scale, y_scale) = (x_scale as i32, y_scale as i32);
            shaping
                .shaper
                .set_size(&mut shaping.font, units, x_scale, y_scale);
            shaping.is_sized = true;
        }
        Some(shaping)
    }
}
