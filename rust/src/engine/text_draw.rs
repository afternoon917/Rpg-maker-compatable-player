//! Strings: `src/text.cpp`, the codes of the extra font (`Utils::ExFontNext`) and the
//! breaking of long lines (`Game_Message::WordWrap`).
//!
//! `Bitmap::TextDraw` of the original takes `Font::current` and the system graphic, or the
//! black one (`Cache::SystemOrBlack`), and calls [`draw`], [`draw_color`] or
//! [`draw_color_in`].

use std::borrow::Cow;

use super::font::{Font, Ink, Unit, is_control_character};
use super::game::Game;
use super::message::parse_param_list;
use crate::fontfile::face::Shaped;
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

/// The same for `$[column,row]` or `$[number]` of the Maniac patch. The place can be outside of
/// the picture, then nothing is drawn.
pub fn exfont_glyph_at(numbers: [Option<i32>; 2]) -> u32 {
    let (column, row) = match numbers {
        [Some(column), Some(row)] => (column, row),
        [number, _] => (number.unwrap_or(0) % 13, number.unwrap_or(0) / 13),
    };
    (0xff << 16) | ((row as u32) << 8) | column as u32
}

/// With the Maniac patch: `text` with numbers for the variables in `$[\\V[1]]`. For texts that
/// are drawn as they are in the database.
pub fn resolve_symbols<'a>(game: &Game, text: &'a str) -> Cow<'a, str> {
    let is_needed =
        game.env.is_patch_maniac() && text.contains("$[") && text.contains(game.env.escape_char);
    if !is_needed {
        return text.into();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(&character) = chars.get(at) {
        at += 1;
        result.push(character);
        if character == '$' && chars.get(at) == Some(&'[') {
            let numbers;
            (numbers, at) = parse_param_list(game, &chars, at);
            let glyph = exfont_glyph_at(numbers);
            result += &format!("[{},{}]", glyph & 0xff, glyph >> 8 & 0xff);
        }
    }
    result.into()
}

/// `$[column,row]` without variables. `text` begins behind the bracket and then ends behind the
/// other one.
fn numbered_symbol(text: &mut std::str::Chars) -> u32 {
    let mut numbers = [None; 2];
    let (mut place, mut number, mut is_valid) = (0, 0i32, true);
    loop {
        let character = text.next().filter(|&character| character != ']');
        match character.map(|character| (character, character.to_digit(10))) {
            _ if !is_valid && character.is_some() => {}
            Some((_, Some(digit))) => {
                number = number.wrapping_mul(10).wrapping_add(digit as i32);
            }
            Some((',', _)) | None => {
                if let Some(entry) = numbers.get_mut(place) {
                    *entry = Some(std::mem::take(&mut number));
                }
                place += 1;
            }
            // The rest up to the bracket does not count
            _ => is_valid = false,
        }
        if character.is_none() {
            return exfont_glyph_at(numbers);
        }
    }
}

fn plain(character: char) -> Unit {
    Unit {
        glyph: character.into(),
        is_exfont: false,
    }
}

/// `Utils::TextNext` without an escape character: all units of `text`. NUL is left out.
pub fn units<'a>(font: &Font, text: &'a str) -> impl Iterator<Item = Unit> + use<'a> {
    let has_numbered_symbols = font.has_numbered_symbols;
    let mut rest = text.chars();
    std::iter::from_fn(move || {
        loop {
            let character = rest.next()?;
            if character == '$' {
                let mut after = rest.clone();
                let glyph = match after.next() {
                    Some('[') if has_numbered_symbols => Some(numbered_symbol(&mut after)),
                    letter => letter.and_then(exfont_glyph),
                };
                if let Some(glyph) = glyph {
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
    let ink = Ink::System(system, color);
    let width = draw_units(dest, (x, y), font, units(font, text), ink);
    (width, size.height)
}

/// The same for the units of a text. Returns the width.
pub fn draw_units(
    dest: &mut Bitmap,
    (x, y): (i32, i32),
    font: &Font,
    units: impl Iterator<Item = Unit>,
    ink: Ink,
) -> i32 {
    let mut width = 0_i32;
    if font.can_shape() {
        for piece in shape(font, units) {
            let at = (x.wrapping_add(width), y);
            width = width.wrapping_add(match piece {
                Piece::Unit(unit) => font.render(dest, at, unit, ink),
                Piece::Glyph(glyph) => font.render_shaped(dest, at, &glyph, ink),
            });
        }
    } else {
        for unit in units {
            let at = (x.wrapping_add(width), y);
            width = width.wrapping_add(font.render(dest, at, unit, ink));
        }
    }
    width
}

/// A part of a text that is drawn at once
enum Piece {
    Unit(Unit),
    Glyph(Shaped),
}

/// `Shape` for the characters between two symbols of the extra font. Control characters do not
/// divide the text; they come before it.
fn shape(font: &Font, units: impl Iterator<Item = Unit>) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut text = Vec::new();
    let end_text = |text: &mut Vec<u32>, pieces: &mut Vec<Piece>| {
        if !text.is_empty() {
            pieces.extend(font.shape(text).into_iter().map(Piece::Glyph));
            text.clear();
        }
    };
    for unit in units {
        if unit.is_exfont {
            end_text(&mut text, &mut pieces);
            pieces.push(Piece::Unit(unit));
        } else if is_control_character(unit.glyph) {
            pieces.push(Piece::Unit(unit));
        } else {
            text.push(unit.glyph);
        }
    }
    end_text(&mut text, &mut pieces);
    pieces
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
            height = height.wrapping_add(font.size(plain('\n')).height);
        } else {
            let at = (x.wrapping_add(line), y.wrapping_add(height));
            line = line.wrapping_add(font.render(dest, at, plain(character), Ink::Color(color)));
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
    size_of_units(font, units(font, text))
}

pub fn size_of_units(font: &Font, units: impl Iterator<Item = Unit>) -> Rect {
    let add = |sum: Rect, size: Rect| {
        let width = sum.width.wrapping_add(size.width);
        Rect::new(0, 0, width, sum.height.max(size.height))
    };
    if !font.can_shape() {
        return units.fold(Rect::default(), |sum, unit| add(sum, font.size(unit)));
    }
    let pieces = shape(font, units).into_iter();
    pieces.fold(Rect::default(), |mut sum, piece| match piece {
        Piece::Unit(unit) => add(sum, font.size(unit)),
        Piece::Glyph(glyph) => {
            // Sic: it is not drawn there
            sum.width = sum.width.wrapping_add(glyph.offset_x);
            add(sum, font.shaped_size(&glyph))
        }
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
    use crate::engine::font::Style;
    use crate::engine::testing::{database, game_with, map_with};
    use crate::engine::variables::Op;

    fn glyphs(font: &Font, text: &str) -> Vec<(u32, bool)> {
        units(font, text)
            .map(|unit| (unit.glyph, unit.is_exfont))
            .collect()
    }

    #[test]
    fn dollar_and_a_letter_are_one_symbol() {
        let exfont = |letter| (exfont_glyph(letter).unwrap(), true);
        let plain = |character: char| (u32::from(character), false);
        let font = Font::new(Some(1252), false);
        let glyphs = |text| glyphs(&font, text);
        assert_eq!(exfont_glyph('A'), Some(0xff_0000));
        assert_eq!(exfont_glyph('n'), Some(0xff_0300));
        assert_eq!(glyphs("$A$z"), [exfont('A'), exfont('z')]);
        assert_eq!(glyphs("$$B"), [plain('$'), exfont('B')]);
        assert_eq!(glyphs("$1$"), [plain('$'), plain('1'), plain('$')]);
        assert_eq!(glyphs("a\0b"), [plain('a'), plain('b')]);
        let brackets = ['$', '[', '1', ']'].map(plain);
        assert_eq!(glyphs("$[1]"), brackets);
    }

    #[test]
    fn symbols_with_numbers() {
        let mut font = Font::new(Some(1252), false);
        font.has_numbered_symbols = true;
        for (text, column, row) in [
            ("$[14]", 1, 1),
            ("$[2,3]", 2, 3),
            ("$[2,3,4]", 2, 3),
            ("$[]", 0, 0),
            ("$[,5]", 0, 5),
            ("$[1x,5]", 1, 0),
            ("$[1,5x7]", 1, 5),
            ("$[14", 1, 1),
        ] {
            let glyph = 0xff_0000 | row << 8 | column;
            assert_eq!(glyphs(&font, text), [(glyph, true)], "{text}");
        }
        let after = glyphs(&font, "$[1]$A");
        assert_eq!(after, [(0xff_0001, true), (0xff_0000, true)]);
    }

    #[test]
    fn symbols_with_variables() {
        let mut game = game_with(database(), map_with(vec![]));
        game.variables.op(1, Op::Set, 14);
        game.variables.op(2, Op::Set, -1);
        let text = "a$[\\V[1]] $[2,\\v[1]]$[\\V[2]]$A";
        assert_eq!(resolve_symbols(&game, text), text);
        game.env.config.patch_maniac = 1;
        assert_eq!(resolve_symbols(&game, text), "a$[1,1] $[2,14]$[255,255]$A");
        assert_eq!(resolve_symbols(&game, "$[3]\\V[1]"), "$[3,0]\\V[1]");
    }

    #[test]
    fn lines_are_cut_at_spaces() {
        let font = Font::new(Some(1252), false);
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

    /// A saved game can have any number as the space between letters.
    #[test]
    fn widths_that_are_too_large_wrap() {
        let font = Font::new(Some(1252), false);
        let style = Style {
            letter_spacing: i32::MAX - 6,
            ..Default::default()
        };
        let font = font.with_style(style);
        let mut dest = Bitmap::new(20, 20, true).unwrap();
        let system = Bitmap::new(160, 80, true).unwrap();
        let size = draw(&mut dest, (0, 0), &font, (&system, 0), "abc", Align::Left);
        assert_eq!(size, (i32::MAX.wrapping_mul(3), 12));
        let width = draw_color(&mut dest, 0, 0, &font, Color::new(1, 2, 3, 4), "abc").0;
        assert_eq!(width, i32::MAX.wrapping_mul(3));
    }
}
