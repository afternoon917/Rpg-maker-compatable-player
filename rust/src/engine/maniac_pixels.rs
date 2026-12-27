//! Pixels in variables and numbers in texts, for the commands of the Maniac patch: the parts of
//! `src/maniac_patch.cpp` that are about images.
//!
//! A pixel in a variable is `0xAARRGGBB`. The colors have alpha multiplied into them, so a
//! transparent pixel is always 0; the patch itself keeps its color.

use super::game::Game;
use super::variables::Variables;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::blend_mode::BlendMode;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// How an area with parts outside of an image lies in the variables, row after row
struct Walk {
    /// The part of the area inside of the image
    visible: Rect,
    /// Of a whole row
    width: i32,
    /// Pixels outside, on both sides of a visible row
    left: i32,
    right: i32,
    /// Rows outside
    above: i32,
    below: i32,
}

impl Walk {
    /// `None` if nothing is visible.
    fn new(image: &Bitmap, area: &Rect) -> Option<Self> {
        if area.is_empty() {
            return None;
        }
        let visible = image.rect().sub_rect(area);
        if visible.is_empty() {
            return None;
        }
        Some(Self {
            visible,
            width: area.width,
            left: area.x.min(0).wrapping_neg(),
            right: area.right().wrapping_sub(image.width()).max(0),
            above: area.y.min(0).wrapping_neg(),
            below: area.bottom().wrapping_sub(image.height()).max(0),
        })
    }

    /// Pixels in the rows above and below
    fn rows_outside(&self) -> (i64, i64) {
        let pixels = |rows: i32| i64::from(rows) * i64::from(self.width);
        (pixels(self.above), pixels(self.below))
    }
}

/// `WritePixelsFromBitmapToVariable`: puts the pixels of `area` into variables, row by row, and
/// 0 for those outside of the image. False if nothing of `area` is inside, then no variable
/// changes. With `ignore_alpha` the highest byte is 0.
pub fn pixels_to_variables(
    game: &mut Game,
    bitmap: &Bitmap,
    area: Rect,
    first_variable: i32,
    ignore_alpha: bool,
) -> bool {
    let Some(walk) = Walk::new(bitmap, &area) else {
        return false;
    };
    let visible = walk.visible;
    let Some(mut frame) = Bitmap::new(visible.width, visible.height, !ignore_alpha) else {
        return false;
    };
    let mode = match ignore_alpha {
        true => BlendMode::NormalWithoutAlpha,
        false => BlendMode::Default,
    };
    frame.mode_blit(0, 0, bitmap, &visible, Opacity::OPAQUE, mode);

    let variables = &mut game.variables;
    let (outside_above, outside_below) = walk.rows_outside();
    let mut id = i64::from(first_variable);
    clear_variables(variables, &mut id, outside_above);
    for row in frame.pixels().chunks_exact(visible.width as usize) {
        clear_variables(variables, &mut id, walk.left.into());
        for (variable, pixel) in range(variables, id, visible.width).iter_mut().zip(row) {
            *variable = match ignore_alpha {
                true => pixel & 0xFF_FFFF,
                false => *pixel,
            } as i32;
        }
        id += i64::from(visible.width);
        clear_variables(variables, &mut id, walk.right.into());
    }
    clear_variables(variables, &mut id, outside_below);
    true
}

/// `GetWritableRange`. Empty for an ID below 1, where the original writes outside of its memory,
/// and for one that is too large. There it needs more memory than there is.
fn range(variables: &mut Variables, id: i64, length: i32) -> &mut [i32] {
    match i32::try_from(id) {
        Ok(id @ 1..=Variables::MAX_ID) => variables.range_mut(id, length),
        _ => &mut [],
    }
}

fn clear_variables(variables: &mut Variables, id: &mut i64, length: i64) {
    if length > 0 {
        let first = (*id).max(1);
        *id += length;
        let last = (*id).min(i64::from(Variables::MAX_ID) + 1);
        range(variables, first, (last - first).max(0) as i32).fill(0);
    }
}

/// `WritePixelsFromVariableToBitmap`: the opposite of [`pixels_to_variables`]. The pixels are
/// drawn over those that are there, with `clear` over an empty area. `ignore_alpha` replaces
/// all of them, with the highest bytes of the variables without a meaning.
pub fn variables_to_pixels(
    game: &mut Game,
    bitmap: &mut Bitmap,
    area: Rect,
    first_variable: i32,
    clear: bool,
    ignore_alpha: bool,
) -> bool {
    let Some(walk) = Walk::new(bitmap, &area) else {
        return false;
    };
    let visible = walk.visible;
    let Some(mut frame) = Bitmap::new(visible.width, visible.height, !ignore_alpha) else {
        return false;
    };
    let mut id = i64::from(first_variable) + walk.rows_outside().0 + i64::from(walk.left);
    for row in { frame.pixels_mut() }.chunks_exact_mut(visible.width as usize) {
        let variables = range(&mut game.variables, id, visible.width);
        for (pixel, variable) in row.iter_mut().zip(variables) {
            *pixel = *variable as u32;
        }
        id += i64::from(walk.width);
    }

    if clear {
        bitmap.clear_rect(&Rect::new(area.x, area.y, visible.width, visible.height));
    }
    let mode = match ignore_alpha {
        true => BlendMode::NormalWithoutAlpha,
        false => BlendMode::Normal,
    };
    // Sic: the visible part goes to the corner of the whole area
    bitmap.mode_blit(area.x, area.y, &frame, &frame.rect(), Opacity::OPAQUE, mode);
    true
}

/// `DecodeStringToInt`: the number of a variable in the text of a command, with 5 bits in each
/// letter. The last one is in upper case.
pub fn decode_string_to_int(text: &str) -> Option<i32> {
    let (last, others) = text.as_bytes().split_last()?;
    if others.len() > 5 {
        return None;
    }
    let digit = |letter: u8, first: u8| {
        let digit = i32::from(letter as i8) - i32::from(first) + 1;
        (0..32).contains(&digit).then_some(digit)
    };
    let mut number = digit(*last, b'A')?;
    for (at, letter) in (1..).zip(others.iter().rev()) {
        // The highest bits of the sixth letter are lost
        number = number.wrapping_add(digit(*letter, b'a')? << (at * 5));
    }
    Some(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::game;
    use crate::engine::variables::Op;

    /// 4x3 with the pixels 1 to 12
    fn image() -> Bitmap {
        let mut bitmap = Bitmap::new(4, 3, true).unwrap();
        for (pixel, value) in bitmap.pixels_mut().iter_mut().zip(1..) {
            *pixel = 0xFF00_0000 | value;
        }
        bitmap
    }

    fn read(area: Rect, first: i32) -> (bool, Vec<i32>) {
        let mut game = game(vec![]);
        for id in 1..=30 {
            game.variables.op(id, Op::Set, -1);
        }
        let result = pixels_to_variables(&mut game, &image(), area, first, true);
        let values = game.variables.data()[..30].to_vec();
        let end = values.iter().rposition(|value| *value != -1);
        (result, values[..end.map_or(0, |end| end + 1)].to_vec())
    }

    #[test]
    fn pixels_outside_are_zero() {
        assert_eq!(read(Rect::new(1, 1, 2, 2), 1).1, [6, 7, 10, 11]);
        assert_eq!(read(Rect::new(1, 1, 2, 2), 3).1, [-1, -1, 6, 7, 10, 11]);
        let left_above = [0, 0, 0, 0, 1, 2, 0, 5, 6, 0, 9, 10];
        assert_eq!(read(Rect::new(-1, -1, 3, 4), 1).1, left_above);
        let right = [4, 0, 8, 0, 12, 0, 0, 0];
        assert_eq!(read(Rect::new(3, 0, 2, 4), 1).1, right);
        for nothing in [
            Rect::new(0, 0, 0, 2),
            Rect::new(4, 0, 2, 2),
            Rect::new(0, -2, 2, 2),
            Rect::new(0, 0, 2, -2),
        ] {
            assert_eq!(read(nothing, 1), (false, vec![]));
        }
    }

    #[test]
    fn alpha_can_be_left_out() {
        let mut game = game(vec![]);
        let area = Rect::new(0, 0, 1, 1);
        pixels_to_variables(&mut game, &image(), area, 1, false);
        assert_eq!(game.variables.get(1), 0xFF00_0001_u32 as i32);
        // Without an alpha channel all pixels are opaque
        let empty = Bitmap::new(2, 2, false).unwrap();
        pixels_to_variables(&mut game, &empty, area, 1, false);
        assert_eq!(game.variables.get(1), 0xFF00_0000_u32 as i32);
        pixels_to_variables(&mut game, &empty, area, 1, true);
        assert_eq!(game.variables.get(1), 0);
    }

    #[test]
    fn pixels_from_variables() {
        let mut game = game(vec![]);
        let values = [0, 0xFF00_0021_u32 as i32, 0, 0x22];
        game.variables.range_mut(1, 4).copy_from_slice(&values);
        let mut draw = |clear, ignore_alpha| {
            let mut bitmap = image();
            let area = Rect::new(2, 1, 2, 2);
            assert!(variables_to_pixels(
                &mut game,
                &mut bitmap,
                area,
                1,
                clear,
                ignore_alpha
            ));
            [6, 7, 10, 11].map(|at| bitmap.pixels()[at])
        };
        // 0x22 without alpha is added
        let sum = 0xFF00_0000 | (12 + 0x22);
        assert_eq!(
            draw(false, false),
            [0xFF00_0007, 0xFF00_0021, 0xFF00_000B, sum]
        );
        assert_eq!(draw(true, false), [0, 0xFF00_0021, 0, 0x22]);
        let opaque = [0, 0x21, 0, 0x22].map(|pixel| pixel | 0xFF00_0000);
        assert_eq!(draw(false, true), opaque);
    }

    #[test]
    fn huge_areas_are_harmless() {
        let mut game = game(vec![]);
        let mut bitmap = image();
        const EXTREME: [i32; 5] = [i32::MIN, -1 << 24, 0, 3, i32::MAX];
        for start in EXTREME {
            for size in EXTREME {
                for id in EXTREME {
                    for area in [
                        Rect::new(start, 0, size, 2),
                        Rect::new(0, start, 2, size),
                        Rect::new(start, start, size, size),
                    ] {
                        pixels_to_variables(&mut game, &bitmap, area, id, false);
                        variables_to_pixels(&mut game, &mut bitmap, area, id, true, false);
                    }
                }
            }
        }
    }

    #[test]
    fn numbers_in_texts() {
        assert_eq!(decode_string_to_int("A"), Some(1));
        assert_eq!(decode_string_to_int("@"), Some(0));
        assert_eq!(decode_string_to_int("_"), Some(31));
        assert_eq!(decode_string_to_int("aB"), Some(32 + 2));
        assert_eq!(decode_string_to_int("baB"), Some(2 * 1024 + 32 + 2));
        assert_eq!(decode_string_to_int("b`````A"), None);
        assert_eq!(decode_string_to_int("b`A"), Some(2049));
        assert_eq!(decode_string_to_int("a````A"), Some((1 << 25) + 1));
        for text in ["", "a", "AB", "\u{e9}", "a B"] {
            assert_eq!(decode_string_to_int(text), None, "{text}");
        }
    }
}
