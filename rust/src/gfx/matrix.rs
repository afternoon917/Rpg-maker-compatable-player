//! Positions in scaled and rotated images: `src/transform.h` and the part of pixman behind it.
//!
//! All numbers have 16 bits after the binary point. Their rounding decides which pixel is
//! drawn, so every step is the same as in pixman.

use std::ops::Range;

pub const ONE: i32 = 1 << 16;

/// The conversion from `double` to `int`. Numbers that do not fit become the smallest one, as
/// on the processor of the reference; the language does not define them.
pub fn to_int(value: f64) -> i32 {
    if value > -2_147_483_649.0 && value < 2_147_483_648.0 {
        value as i32
    } else {
        i32::MIN
    }
}

fn to_fixed(value: f64) -> i32 {
    to_int(value * 65536.0)
}

/// Turns a position in the target into the one in the image. The third row of the matrix is
/// always 0, 0, 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matrix([[i32; 3]; 2]);

impl Matrix {
    pub const IDENTITY: Matrix = Matrix([[ONE, 0, 0], [0, ONE, 0]]);

    pub fn scale(x: f64, y: f64) -> Self {
        Self([[to_fixed(x), 0, 0], [0, to_fixed(y), 0]])
    }

    pub fn translation(x: i32, y: i32) -> Self {
        Self([[ONE, 0, x.wrapping_shl(16)], [0, ONE, y.wrapping_shl(16)]])
    }

    pub fn rotation(angle: f64) -> Self {
        let (cos, sin) = (to_fixed(angle.cos()), to_fixed(angle.sin()));
        Self([[cos, sin.wrapping_neg(), 0], [sin, cos, 0]])
    }

    /// Swaps left and right, or top and bottom, of an image.
    pub fn flip(horizontal: bool, vertical: bool, width: i32, height: i32) -> Self {
        let axis = |flip, size: i32| {
            if flip {
                (-ONE, size.wrapping_shl(16))
            } else {
                (ONE, 0)
            }
        };
        let (scale_x, x) = axis(horizontal, width);
        let (scale_y, y) = axis(vertical, height);
        Self([[scale_x, 0, x], [0, scale_y, y]])
    }

    /// The matrix product `self * other`. Sic: stays as it is when a number gets too large.
    pub fn multiply(self, other: Self) -> Self {
        let mut result = self;
        for (row, [a, b, c]) in result.0.iter_mut().zip(self.0) {
            for (column, to) in row.iter_mut().enumerate() {
                let product = |a: i32, b: i32| (a as i64 * b as i64 + 0x8000) >> 16;
                let moved = if column == 2 { c as i64 } else { 0 };
                let sum = product(a, other.0[0][column]) + product(b, other.0[1][column]) + moved;
                let Ok(sum) = i32::try_from(sum) else {
                    return self;
                };
                *to = sum;
            }
        }
        result
    }

    /// `None` when there is no inverse, or none that fits. The original goes on with undefined
    /// numbers then.
    pub fn inverse(&self) -> Option<Self> {
        let double = |row: [i32; 3]| row.map(|part| part as f64 / 65536.0);
        let m = [double(self.0[0]), double(self.0[1]), [0.0, 0.0, 1.0]];
        // The same steps as in `pixman_f_transform_invert`
        const A: [usize; 3] = [2, 2, 1];
        const B: [usize; 3] = [1, 0, 0];
        let mut det = 0.0;
        for i in 0..3 {
            let p = m[i][0] * (m[A[i]][2] * m[B[i]][1] - m[A[i]][1] * m[B[i]][2]);
            det += if i == 1 { -p } else { p };
        }
        if det == 0.0 {
            return None;
        }
        let det = 1.0 / det;
        let mut result = Self::IDENTITY;
        for (j, row) in result.0.iter_mut().enumerate() {
            for (i, to) in row.iter_mut().enumerate() {
                let p = m[A[i]][A[j]] * m[B[i]][B[j]] - m[A[i]][B[j]] * m[B[i]][A[j]];
                let value = det * if (i + j) % 2 != 0 { -p } else { p };
                if !(-32767.0..=32767.0).contains(&value) {
                    return None;
                }
                *to = to_int((value * 65536.0 + 0.5).floor());
            }
        }
        Some(result)
    }

    /// How far the position moves from one column to the next.
    pub fn step(&self) -> [i32; 2] {
        [self.0[0][0], self.0[1][0]]
    }

    /// Whether there is no rotation.
    pub fn is_scale(&self) -> bool {
        self.0[0][1] == 0 && self.0[1][0] == 0
    }

    /// Whether this turns by exactly 90 or 270 degrees and does not scale.
    pub fn is_quarter_turn(&self) -> bool {
        let [[scale_x, x, _], [y, scale_y, _]] = self.0;
        scale_x == 0 && scale_y == 0 && matches!((x, y), (ONE, -65536) | (-65536, ONE))
    }

    /// Position in the image for the center of a pixel of the target.
    pub fn center(&self, x: i32, y: i32) -> [i64; 2] {
        self.0.map(|[a, b, c]| {
            let (a, b) = (a as i64, b as i64);
            a * x as i64 + b * y as i64 + c as i64 + (((a + b) * 0x8000 + 0x8000) >> 16)
        })
    }

    /// Smallest and largest position for the centers of the pixels in `x` and `y`, which must
    /// not be empty. `None` when a position does not fit.
    fn bounds_of_centers(&self, x: &Range<i32>, y: &Range<i32>) -> Option<[Range<i32>; 2]> {
        let corners = [
            self.center(x.start, y.start),
            self.center(x.end - 1, y.start),
            self.center(x.start, y.end - 1),
            self.center(x.end - 1, y.end - 1),
        ];
        let mut bounds = [0..0, 0..0];
        for (axis, bounds) in bounds.iter_mut().enumerate() {
            let positions = corners.map(|corner| corner[axis]);
            let smallest = positions.iter().min()?;
            let largest = positions.iter().max()?;
            *bounds = i32::try_from(*smallest).ok()?..i32::try_from(*largest).ok()?;
        }
        Some(bounds)
    }

    /// `None` when pixman draws nothing at all, because it counts in 16 bits, with one pixel
    /// more at every side. Otherwise whether all pixels of the target in `x` and `y` are inside
    /// of an image of this size.
    pub fn covers(&self, x: Range<i32>, y: Range<i32>, width: i32, height: i32) -> Option<bool> {
        let fits =
            |range: &Range<i32>| range.start > i16::MIN as i32 && range.end < i16::MAX as i32;
        if !fits(&x) || !fits(&y) {
            return None;
        }
        let larger = |range: &Range<i32>| range.start - 1..range.end + 1;
        for bounds in self.bounds_of_centers(&larger(&x), &larger(&y))? {
            bounds.start.checked_sub(9)?;
            bounds.end.checked_add(7)?;
        }
        let [x, y] = self.bounds_of_centers(&x, &y)?;
        let inside = |bounds: Range<i32>, size| bounds.start > 0 && (bounds.end - 1) >> 16 < size;
        Some(inside(x, width) && inside(y, height))
    }

    /// The smallest rectangle around an image after this transformation, as left, top, right
    /// and bottom (`TransformRectangle`). Sic: everything is cut to 16 bits.
    pub fn bounds(&self, width: i32, height: i32) -> [i32; 4] {
        let (width, height) = (width as i16, height as i16);
        let mut bounds = [0, 0, width, height];
        for (i, corner) in [(0, 0), (width, 0), (width, height), (0, height)]
            .into_iter()
            .enumerate()
        {
            let [Ok(x), Ok(y)] = self.0.map(|[a, b, c]| {
                let sum = a as i64 * corner.0 as i64 + b as i64 * corner.1 as i64 + c as i64;
                i32::try_from(sum)
            }) else {
                break;
            };
            let floor = |position: i32| position >> 16;
            let ceil = |position: i32| position.wrapping_add(ONE - 1) >> 16;
            if i == 0 {
                bounds = [floor(x), floor(y), ceil(x), ceil(y)].map(|bound| bound as i16);
                continue;
            }
            let [x1, y1, x2, y2] = &mut bounds;
            for (bound, new) in [(x1, floor(x)), (y1, floor(y))] {
                if new < *bound as i32 {
                    *bound = new as i16;
                }
            }
            for (bound, new) in [(x2, ceil(x)), (y2, ceil(y))] {
                if new > *bound as i32 {
                    *bound = new as i16;
                }
            }
        }
        bounds.map(i32::from)
    }
}

/// The columns whose position is inside of an image with `size` pixels. `start` is the position
/// for the first of `count` columns, `step` the distance to the next one.
pub fn columns_inside(start: i64, step: i32, size: i32, count: usize) -> Range<usize> {
    // A position on the border belongs to the pixel before it
    let (first, last) = (1, (size as i64) << 16);
    let step = step as i64;
    let (from, to) = match step {
        0 if (first..=last).contains(&start) => (0, count as i64),
        0 => (0, 0),
        1.. => (
            div_ceil(first - start, step),
            (last - start).div_euclid(step) + 1,
        ),
        _ => (
            div_ceil(start - last, -step),
            (start - first).div_euclid(-step) + 1,
        ),
    };
    let from = from.clamp(0, count as i64);
    from as usize..to.clamp(from, count as i64) as usize
}

/// For a positive divisor
fn div_ceil(a: i64, b: i64) -> i64 {
    -(-a).div_euclid(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns() {
        for size in [0, 1, 3, 40] {
            for step in [
                -200_000, -65536, -40_000, -1, 0, 1, 7, 30_000, 65536, 100_001,
            ] {
                for start in [
                    -300_000, -65536, -1, 0, 1, 2, 65535, 65536, 65537, 700_000, 2_621_441,
                ] {
                    let is_inside = |column: &usize| {
                        let position = start + *column as i64 * step as i64;
                        (0..size as i64).contains(&((position - 1) >> 16))
                    };
                    let expected: Vec<_> = (0..50).filter(is_inside).collect();
                    let columns: Vec<_> = columns_inside(start, step, size, 50).collect();
                    assert_eq!(columns, expected, "{start} {step} {size}");
                }
            }
        }
    }
}
