//! Fixed point numbers: what is needed of `ftcalc.c` and `fttrigon.c`.
//!
//! FreeType calculates with the type `long`, which has 64 bits on all but some old phones. All
//! operations wrap around, as they do there.

/// `FT_Vector`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl Point {
    pub fn plus(self, other: Point) -> Point {
        Point {
            x: self.x.wrapping_add(other.x),
            y: self.y.wrapping_add(other.y),
        }
    }

    pub fn minus(self, other: Point) -> Point {
        Point {
            x: self.x.wrapping_sub(other.x),
            y: self.y.wrapping_sub(other.y),
        }
    }

    /// `FT_MulFix` for both coordinates
    pub fn scaled(self, x_scale: i64, y_scale: i64) -> Point {
        Point {
            x: mul_fix(self.x, x_scale),
            y: mul_fix(self.y, y_scale),
        }
    }
}

/// `FT_UnitVector`: 0x4000 is 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Direction {
    pub x: i16,
    pub y: i16,
}

/// The digits behind the point are rounded away, halves go away from 0.
fn shift_rounded(product: i64, bits: u32) -> i64 {
    let half = 1 << (bits - 1);
    product.wrapping_add(half + (product >> 63)) >> bits
}

/// `FT_MulFix`: 0x10000 is 1
#[inline]
pub fn mul_fix(a: i64, b: i64) -> i64 {
    shift_rounded(a.wrapping_mul(b), 16)
}

/// `TT_MulFix14`
#[inline]
pub fn mul_fix14(a: i64, b: i16) -> i64 {
    shift_rounded(a.wrapping_mul(i64::from(b)), 14)
}

/// `TT_DotFix14`
#[inline]
pub fn dot_fix14(a: Point, b: Direction) -> i64 {
    let x = a.x.wrapping_mul(i64::from(b.x));
    let y = a.y.wrapping_mul(i64::from(b.y));
    shift_rounded(x.wrapping_add(y), 14)
}

/// The library gives this for a division by 0.
const TOO_LARGE: u64 = 0x7fff_ffff;

fn with_sign(value: u64, is_negative: bool) -> i64 {
    let value = value as i64;
    if is_negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// `FT_MulDiv`: a * b / c, rounded
pub fn mul_div(a: i64, b: i64, c: i64) -> i64 {
    let divisor = c.unsigned_abs();
    let product = a.unsigned_abs().wrapping_mul(b.unsigned_abs());
    let quotient = product
        .wrapping_add(divisor >> 1)
        .checked_div(divisor)
        .unwrap_or(TOO_LARGE);
    with_sign(quotient, (a < 0) ^ (b < 0) ^ (c < 0))
}

/// `FT_MulDiv_No_Round`
pub fn mul_div_cut(a: i64, b: i64, c: i64) -> i64 {
    let product = a.unsigned_abs().wrapping_mul(b.unsigned_abs());
    let quotient = product.checked_div(c.unsigned_abs()).unwrap_or(TOO_LARGE);
    with_sign(quotient, (a < 0) ^ (b < 0) ^ (c < 0))
}

/// `FT_DivFix`
pub fn div_fix(a: i64, b: i64) -> i64 {
    let divisor = b.unsigned_abs();
    let quotient = (a.unsigned_abs() << 16)
        .wrapping_add(divisor >> 1)
        .checked_div(divisor)
        .unwrap_or(TOO_LARGE);
    with_sign(quotient, (a < 0) ^ (b < 0))
}

/// `FT_PIX_FLOOR`: 64 for each pixel
#[inline]
pub fn floor(value: i64) -> i64 {
    value & !63
}

/// `FT_PIX_ROUND`
#[inline]
pub fn round(value: i64) -> i64 {
    floor(value.wrapping_add(32))
}

/// `FT_PIX_CEIL`
#[inline]
pub fn ceil(value: i64) -> i64 {
    floor(value.wrapping_add(63))
}

/// `Normalize`: a vector of the length 1. `None` for a vector without a direction.
pub fn normalize(x: i64, y: i64) -> Option<Direction> {
    if x == 0 && y == 0 {
        return None;
    }
    let vector = with_length_one(Point { x, y });
    Some(Direction {
        x: (vector.x / 4) as i16,
        y: (vector.y / 4) as i16,
    })
}

/// `FT_Vector_NormLen`, without the length that it returns
fn with_length_one(vector: Point) -> Point {
    // The library stores both in 32 bits at first.
    let (x, y) = (vector.x as i32, vector.y as i32);
    if x == 0 || y == 0 {
        let one = |value: i32| i64::from(value.signum()) * 0x10000;
        return Point {
            x: if x == 0 { vector.x } else { one(x) },
            y: if y == 0 { vector.y } else { one(y) },
        };
    }

    let (mut long, mut high) = (x.unsigned_abs(), y.unsigned_abs());
    let estimate = |x: u32, y: u32| x.max(y).wrapping_add(x.min(y) >> 1);
    let mut length = estimate(long, high);
    let zeros = length.leading_zeros() as i32;
    let shift = zeros - 15 - i32::from(length >= 0xaaaa_aaaa_u32 >> zeros);
    if shift > 0 {
        long <<= shift;
        high <<= shift;
        length = estimate(long, high);
    } else {
        long >>= -shift;
        high >>= -shift;
        length >>= -shift;
    }

    // The reciprocal of the length minus 1, with iterations of Newton
    let mut reciprocal = 0x10000_i32.wrapping_sub(length as i32);
    let (x_size, y_size) = (long as i32, high as i32);
    loop {
        let apply = |size: i32| size.wrapping_add(size.wrapping_mul(reciprocal) >> 16);
        let (u, v) = (apply(x_size), apply(y_size));
        let square = u.wrapping_mul(u).wrapping_add(v.wrapping_mul(v));
        let change = square.wrapping_neg() / 0x200;
        let change = change.wrapping_mul(0x10000_i32.wrapping_add(reciprocal) >> 8) / 0x10000;
        reciprocal = reciprocal.wrapping_add(change);
        if change <= 0 {
            let with_sign = |size: i32, sign: i32| {
                let size = i64::from(size as u32);
                if sign < 0 { -size } else { size }
            };
            return Point {
                x: with_sign(u, x),
                y: with_sign(v, y),
            };
        }
    }
}

/// `FT_TRIG_SAFE_MSB`
const SAFE_BIT: i32 = 29;
/// `FT_TRIG_SCALE`
const TRIGONOMETRIC_SCALE: u64 = 0xdbd9_5b16;
/// `FT_TRIG_MAX_ITERS`
const ROTATIONS: u32 = 23;

/// `FT_Hypot`: the length of a vector. The arguments are small here, so nothing overflows.
pub fn hypot(x: i64, y: i64) -> i64 {
    if x == 0 {
        return y.wrapping_abs();
    }
    if y == 0 {
        return x.wrapping_abs();
    }
    // `ft_trig_prenorm`
    let bits = (x.wrapping_abs() | y.wrapping_abs()) as u32;
    let shift = SAFE_BIT - (31 - bits.leading_zeros() as i32);
    let normal = |value: i64| {
        if shift >= 0 {
            value << shift
        } else {
            value >> -shift
        }
    };
    let (x, y) = (normal(x), normal(y));
    // `ft_trig_pseudo_polarize`, without the angle
    let (mut x, mut y) = match (y > x, y > -x, y < -x) {
        (true, true, _) => (y, x.wrapping_neg()),
        (true, false, _) => (x.wrapping_neg(), y.wrapping_neg()),
        (false, _, true) => (y.wrapping_neg(), x),
        (false, _, false) => (x, y),
    };
    for step in 1..ROTATIONS {
        let half = 1 << (step - 1);
        let (old_x, old_y) = (x, y);
        if old_y > 0 {
            x += (old_y + half) >> step;
            y -= (old_x + half) >> step;
        } else {
            x -= (old_y + half) >> step;
            y += (old_x + half) >> step;
        }
    }
    // `ft_trig_downscale`
    let size = x.unsigned_abs().wrapping_mul(TRIGONOMETRIC_SCALE);
    let length = with_sign(size.wrapping_add(0x4000_0000) >> 32, x < 0);
    if shift > 0 {
        (length + (1 << (shift - 1))) >> shift
    } else {
        i64::from((length as u32) << -shift)
    }
}
