//! Widths of characters, as the built-in fonts of `src/font.cpp` have them. A message waits
//! longer for wide ones. M3 adds the drawing.

use super::env::Env;

/// 6 for narrow and 12 for wide characters.
///
/// This is a guess that fits usual texts. The area Text replaces it by the tables of the
/// fonts: which font has a character depends on the encoding of the game and on
/// `System::data.font_id` (`Font::Default`, `find_*_glyph`).
pub fn char_width(_env: &Env, character: char) -> i32 {
    let is_narrow = matches!(character, '\0'..='\u{24F}' | '\u{FF61}'..='\u{FF9F}');
    if is_narrow { 6 } else { 12 }
}

/// Every symbol of the extra font (`$A` in texts)
pub const EXFONT_WIDTH: i32 = 12;
