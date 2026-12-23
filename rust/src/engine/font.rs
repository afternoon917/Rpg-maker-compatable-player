//! Widths of the characters in the built-in fonts, from `src/font.cpp`. A message waits
//! longer for wide ones. M3 adds the drawing.
//!
//! The tables in `font/` come from `tools/generate_font_widths.py`.

use super::env::Env;
use crate::lcf::SaveSystem;
use crate::text::Encoding;

/// `lcf::rpg::System::Font_mincho`
const MINCHO: i32 = 1;

/// Every symbol of the extra font (`$A` in texts)
pub const EXFONT_WIDTH: i32 = 12;

/// The glyphs of one source. Each range is the first code point and the number of further
/// ones, with the highest bit for wide glyphs.
#[derive(Clone, Copy)]
struct GlyphSet(&'static [u8]);

const RMG2000: GlyphSet = GlyphSet(include_bytes!("font/rmg2000.bin"));
const TTYP0: GlyphSet = GlyphSet(include_bytes!("font/ttyp0.bin"));
const SHINONOME_GOTHIC: GlyphSet = GlyphSet(include_bytes!("font/shinonome_gothic.bin"));
const SHINONOME_MINCHO: GlyphSet = GlyphSet(include_bytes!("font/shinonome_mincho.bin"));
const WQY: GlyphSet = GlyphSet(include_bytes!("font/wqy.bin"));
const BAEKMUK: GlyphSet = GlyphSet(include_bytes!("font/baekmuk.bin"));

impl GlyphSet {
    /// Whether the glyph of `code` is wide, `None` if the set has none.
    fn find(self, code: u32) -> Option<bool> {
        let ranges = self.0.as_chunks::<4>().0;
        let first = |&[a, b, _, _]: &[u8; 4]| u32::from(u16::from_le_bytes([a, b]));
        let at = ranges.partition_point(|range| first(range) <= code);
        let range = ranges.get(at.checked_sub(1)?)?;
        let length = u16::from_le_bytes([range[2], range[3]]);
        (code - first(range) <= u32::from(length & 0x7fff)).then_some(length & 0x8000 != 0)
    }
}

/// One of the four built-in fonts: which sets it asks for a glyph, and in which order.
#[derive(Clone, Copy, Debug, Default)]
pub struct Font {
    cjk: bool,
    cp936: bool,
    mincho: bool,
}

impl Font {
    /// `DefaultBitmapFont`. The original compares the names of the encoding, this the code
    /// page that they stand for.
    pub fn new(encoding: Encoding, mincho: bool) -> Self {
        let page = encoding.code_page();
        Self {
            cjk: matches!(page, Some(932 | 936 | 949 | 950)),
            cp936: page == Some(936),
            mincho,
        }
    }

    /// `Font::Default`: the font that the system graphic of the game asks for.
    pub fn current(env: &Env, system: &SaveSystem) -> Self {
        // `Game_System::GetFontId`
        let font_id = if system.graphics_name.is_empty() {
            env.db.system.font_id
        } else {
            system.font_id
        };
        Self::new(env.encoding, font_id == MINCHO)
    }

    /// Pixels that `code` takes: 6 or 12, and 0 for control characters.
    pub fn width(self, code: u32) -> i32 {
        match code {
            0..=0x1f | 0x7f => 0,
            _ if self.is_wide(code) => 12,
            _ => 6,
        }
    }

    fn is_wide(self, code: u32) -> bool {
        // Japanese games get the Shinonome fonts, others begin with narrow ones.
        let found = match (self.cjk, self.mincho) {
            (true, false) => return self.gothic(code),
            (true, true) => return self.mincho(code),
            (false, false) => TTYP0.find(code),
            (false, true) => RMG2000.find(code).or_else(|| TTYP0.find(code)),
        };
        found.unwrap_or_else(|| {
            if self.mincho {
                self.mincho(code)
            } else {
                self.gothic(code)
            }
        })
    }

    /// `find_mincho_glyph`
    fn mincho(self, code: u32) -> bool {
        self.preferred(code)
            .or_else(|| SHINONOME_MINCHO.find(code))
            .unwrap_or_else(|| self.gothic(code))
    }

    /// `find_gothic_glyph`, `find_baekmuk_glyph` and `find_fallback_glyph`
    fn gothic(self, code: u32) -> bool {
        self.preferred(code)
            .or_else(|| SHINONOME_GOTHIC.find(code))
            .or_else(|| BAEKMUK.find(code))
            .or_else(|| WQY.find(code))
            // The replacement glyph is wide.
            .unwrap_or(true)
    }

    /// Simplified Chinese takes WQY before the Japanese fonts.
    fn preferred(self, code: u32) -> Option<bool> {
        if self.cp936 { WQY.find(code) } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected values are FNV-1a hashes over the widths that the original's
    /// `Font::GetSize` gives for the code points up to U+FFFF. Above, every font has
    /// the replacement glyph.
    #[test]
    fn widths_of_all_characters_are_those_of_the_original() {
        let hash = |name: &str, mincho| {
            let font = Font::new(Encoding::for_name(name).unwrap(), mincho);
            assert!((0x1_0000..=0x10_ffff).all(|code| font.width(code) == 12));
            (0..=0xffff).fold(0xcbf2_9ce4_8422_2325_u64, |hash, code| {
                (hash ^ font.width(code) as u64).wrapping_mul(0x100_0000_01b3)
            })
        };
        for (names, expected) in [
            (&["1252", "UTF-8"][..], 0x3acc_481f_8c4b_3453),
            (&["932", "936", "949", "950"][..], 0x3584_b9e5_4975_51f1),
        ] {
            for name in names {
                // Gothic and mincho differ in the pictures only.
                assert_eq!(hash(name, false), expected, "gothic {name}");
                assert_eq!(hash(name, true), expected, "mincho {name}");
            }
        }
    }
}
