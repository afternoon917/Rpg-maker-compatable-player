//! Strings: `src/text.cpp`, the codes of the extra font (`Utils::ExFontNext`) and the
//! breaking of long lines (`Game_Message::WordWrap`).
//!
//! `Bitmap::TextDraw` of the original takes `Font::current` and the system graphic, or the
//! black one (`Cache::SystemOrBlack`), and calls [`draw`], [`draw_color`] or
//! [`draw_color_in`].

use super::font::{Font, HEIGHT, Ink, Unit};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::gfx::rect::Rect;

/// `Text::Alignment`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// The glyph of `$` and `letter`, `None` if that is no symbol of the extra font. It is
/// not a code point: the column is in the low byte and the row above it.
pub fn exfont_glyph(letter: char) -> Option<u32> {
    let symbol = match letter {
        'A'..='Z' => u32::from(letter) - u32::from('A'),
        'a'..='z' => u32::from(letter) - u32::from('a') + 26,
        _ => return None,
    };
    // Above all code points, so that it is no control character
    Some((0xff << 16) | ((symbol / 13) << 8) | (symbol % 13))
}

fn plain(character: char) -> Unit {
    Unit {
        glyph: character.into(),
        is_exfont: false,
    }
}

/// `Utils::TextNext` without an escape character: all units of `text`. NUL is left out.
/// M6 adds `$[x,y]` of the Maniac patch.
pub fn units(text: &str) -> impl Iterator<Item = Unit> + '_ {
    let mut rest = text.chars();
    std::iter::from_fn(move || {
        loop {
            let character = rest.next()?;
            if character == '$' {
                let mut after = rest.clone();
                if let Some(glyph) = after.next().and_then(exfont_glyph) {
                    rest = after;
                    return Some(Unit {
                        glyph,
                        is_exfont: true,
                    });
                }
            }
            if character != '\0' {
                return Some(plain(character));
            }
        }
    })
}

/// `Text::Draw` of a string with a color of the system graphic. For [`Align::Right`] the text
/// ends at `x`. Returns the width of what was drawn and the height of the text.
pub fn draw(
    dest: &mut Bitmap,
    (x, y): (i32, i32),
    font: &Font,
    (system, color): (&Bitmap, i32),
    text: &str,
    align: Align,
) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let size = size(font, text);
    let x = match align {
        Align::Left => x,
        Align::Center => x.wrapping_sub(size.width / 2),
        Align::Right => x.wrapping_sub(size.width),
    };
    let mut width = 0;
    for unit in units(text) {
        let at = (x.wrapping_add(width), y);
        width += font.render(dest, at, unit, Ink::System(system, color));
    }
    (width, size.height)
}

/// `Text::Draw` of a string with a color: no shadow, no extra font, and `\n` starts a new
/// line. Returns the width of the longest line and, as the original, the height of all
/// lines but the last one.
pub fn draw_color(
    dest: &mut Bitmap,
    x: i32,
    y: i32,
    font: &Font,
    color: Color,
    text: &str,
) -> (i32, i32) {
    let (mut line, mut longest, mut height) = (0_i32, 0, 0_i32);
    for character in text.chars().filter(|&character| character != '\0') {
        if character == '\n' {
            longest = longest.max(line);
            line = 0;
            height += HEIGHT;
        } else {
            let at = (x.wrapping_add(line), y.wrapping_add(height));
            line += font.render(dest, at, plain(character), Ink::Color(color));
        }
    }
    (longest.max(line), height)
}

/// `Bitmap::TextDraw` with a rectangle and a color
pub fn draw_color_in(
    dest: &mut Bitmap,
    rect: &Rect,
    font: &Font,
    color: Color,
    text: &str,
    align: Align,
) -> (i32, i32) {
    let free = || rect.width.wrapping_sub(size(font, text).width);
    let x = match align {
        Align::Left => rect.x,
        Align::Center => rect.x.wrapping_add(free() / 2),
        Align::Right => rect.x.wrapping_add(free()),
    };
    draw_color(dest, x, rect.y, font, color, text)
}

/// `Text::GetSize` of a string: the widths added up, so line breaks do not count.
pub fn size(font: &Font, text: &str) -> Rect {
    units(text).fold(Rect::default(), |sum, unit| {
        let size = font.size(unit);
        Rect::new(0, 0, sum.width + size.width, sum.height.max(size.height))
    })
}

/// `Game_Message::WordWrap`: cuts `line` at spaces into parts of at most `limit` pixels
/// and hands each to `part`. A longer word stays whole.
pub fn word_wrap(font: &Font, line: &str, limit: i32, mut part: impl FnMut(&str)) {
    let bytes = line.as_bytes();
    let mut start = 0;
    loop {
        let mut next = start;
        loop {
            let after = bytes.get(next..).unwrap_or_default();
            let space = after.iter().position(|&byte| byte == b' ');
            let end = space.map_or(bytes.len(), |at| next + at);
            if size(font, &line[start..end]).width > limit {
                if next == start {
                    next = end + 1;
                }
                break;
            }
            next = end + 1;
            if next >= bytes.len() {
                break;
            }
        }
        if start != next - 1 {
            part(&line[start..next - 1]);
        }
        start = next;
        if start >= bytes.len() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Encoding;

    fn glyphs(text: &str) -> Vec<(u32, bool)> {
        units(text)
            .map(|unit| (unit.glyph, unit.is_exfont))
            .collect()
    }

    #[test]
    fn dollar_and_a_letter_are_one_symbol() {
        let exfont = |letter| (exfont_glyph(letter).unwrap(), true);
        let plain = |character: char| (u32::from(character), false);
        assert_eq!(exfont_glyph('A'), Some(0xff_0000));
        assert_eq!(exfont_glyph('n'), Some(0xff_0300));
        assert_eq!(glyphs("$A$z"), [exfont('A'), exfont('z')]);
        assert_eq!(glyphs("$$B"), [plain('$'), exfont('B')]);
        assert_eq!(glyphs("$1$"), [plain('$'), plain('1'), plain('$')]);
        assert_eq!(glyphs("a\0b"), [plain('a'), plain('b')]);
    }

    #[test]
    fn lines_are_cut_at_spaces() {
        let font = Font::new(Encoding::for_name("1252").unwrap(), false);
        let wrap = |line, limit| {
            let mut parts = Vec::new();
            word_wrap(&font, line, limit, |part| parts.push(part.to_owned()));
            parts
        };
        assert_eq!(wrap("one two three", 42), ["one two", "three"]);
        assert_eq!(wrap("one two three", 41), ["one", "two", "three"]);
        assert_eq!(wrap("toolong a", 12), ["toolong", "a"]);
        assert_eq!(wrap("a  b", 100), ["a  b"]);
        assert_eq!(wrap("a ", 100), ["a"]);
        assert!(wrap("", 100).is_empty());
        assert!(wrap(" ", 100).is_empty());
    }
}
