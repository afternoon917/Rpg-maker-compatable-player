//! The tables of the conversions between the units of a soundfont. FluidSynth computes them
//! while it is compiled, with functions whose results are not the closest ones; so the same
//! functions are used here.
//!
//! Formulas from FluidSynth 2.6.4 (`src/gentables`), Copyright (C) 2003 Peter Hanappe and
//! others, LGPL 2.1 or later. The functions are from GCE-Math 1.18.0, Copyright (C) 2016-2024
//! Keith O'Hara, Apache License 2.0.

use std::f64::consts::{E, FRAC_PI_2, LN_10};

/// Attenuation in centibels to amplitude
pub static AMPLITUDE: [f64; 1441] = {
    let mut table = [0.0; 1441];
    let mut i = 0;
    while i < table.len() {
        table[i] = exp(i as f64 / -200.0 * ln(10.0));
        i += 1;
    }
    table
};

/// The frequencies of the lowest octave, one for each cent
pub static FREQUENCY: [f64; 1200] = {
    let mut table = [0.0; 1200];
    let mut i = 0;
    while i < table.len() {
        table[i] = 6.875 * exp(i as f64 / 1200.0 * ln(2.0));
        i += 1;
    }
    table
};

pub static CONCAVE: [f64; 128] = {
    let mut table = [0.0; 128];
    let mut i = 1;
    while i < 127 {
        table[i] = curve(127 - i);
        i += 1;
    }
    table[127] = 1.0;
    table
};

pub static CONVEX: [f64; 128] = {
    let mut table = [0.0; 128];
    let mut i = 1;
    while i < 127 {
        table[i] = 1.0 - curve(i);
        i += 1;
    }
    table[127] = 1.0;
    table
};

/// A quarter of a sine
pub static PAN: [f64; 1002] = {
    let mut table = [0.0; 1002];
    let mut i = 0;
    while i < table.len() {
        table[i] = sin(i as f64 * (FRAC_PI_2 / 1001.0));
        i += 1;
    }
    table
};

const fn curve(i: usize) -> f64 {
    -200.0 * 2.0 / 960.0 * ln(i as f64 / 127.0) / LN_10
}

/// Euler's continued fraction, for -17 < `x` < 2
const fn exp(x: f64) -> f64 {
    if x.abs() < f64::MIN_POSITIVE {
        return 1.0;
    }
    if x.abs() < 2.0 {
        return exp_near_zero(x);
    }
    let mut floor = x as i64 as f64;
    if floor > x {
        floor -= 1.0;
    }
    if x - floor >= 0.5 {
        integer_power(E, floor as i64 + sign(x)) * exp_near_zero(x - floor - sign(x) as f64)
    } else {
        integer_power(E, floor as i64) * exp_near_zero(x - floor)
    }
}

/// The whole part of a negative number near the next one is made smaller, not bigger.
const fn sign(x: f64) -> i64 {
    if x < 0.0 { -1 } else { 1 }
}

const fn exp_near_zero(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut depth = 24;
    while depth > 1 {
        let (n, before) = (depth as f64, (depth - 1) as f64);
        sum = 1.0 + x / before - x / n / sum;
        depth -= 1;
    }
    1.0 / (1.0 - x / sum)
}

const fn integer_power(mut base: f64, exponent: i64) -> f64 {
    let mut left = exponent.unsigned_abs();
    let power = match left {
        3 => base * base * base,
        _ => {
            let mut power = 1.0;
            while left > 1 {
                if left % 2 == 1 {
                    power *= base;
                }
                base *= base;
                left /= 2;
            }
            if left == 1 { power * base } else { power }
        }
    };
    if exponent < 0 { 1.0 / power } else { power }
}

/// For 0 < `x` <= 10
const fn ln(x: f64) -> f64 {
    if (x - 1.0).abs() < f64::MIN_POSITIVE {
        return 0.0;
    }
    if 0.5 <= x && x <= 1.5 {
        return ln_near_one(x);
    }
    let mut mantissa = x;
    while mantissa < 1.0 {
        mantissa *= 10.0;
    }
    let mut exponent = 0;
    let mut rest = x;
    while rest < 1.0 {
        let (factor, digits) = match rest {
            ..1e-3 => (1e4, 4),
            ..1e-1 => (1e2, 2),
            _ => (10.0, 1),
        };
        rest *= factor;
        exponent -= digits;
    }
    const WHOLE: [f64; 11] = [
        0.0,
        0.0,
        std::f64::consts::LN_2,
        1.098_612_288_668_109_8,
        1.386_294_361_119_890_6,
        1.609_437_912_434_100_3,
        1.791_759_469_228_055,
        1.945_910_149_055_313_2,
        2.079_441_541_679_835_7,
        2.197_224_577_336_219_6,
        LN_10,
    ];
    let whole = mantissa as usize;
    ln_near_one(mantissa / whole as f64) + WHOLE[whole] + LN_10 * exponent as f64
}

const fn ln_near_one(x: f64) -> f64 {
    let x = (x - 1.0) / (x + 1.0);
    let mut sum = 49.0;
    let mut depth = 24;
    while depth > 0 {
        sum = (2 * depth - 1) as f64 - (depth * depth) as f64 * (x * x) / sum;
        depth -= 1;
    }
    2.0 * x / sum
}

/// For 0 <= `x` <= pi / 2
const fn sin(x: f64) -> f64 {
    if x < f64::MIN_POSITIVE {
        return 0.0;
    }
    if (x - FRAC_PI_2).abs() < f64::MIN_POSITIVE {
        return 1.0;
    }
    let half = x / 2.0;
    let mut sum = 49.0;
    let mut depth = 24;
    while depth > 0 {
        sum = (2 * depth - 1) as f64 - half * half / sum;
        depth -= 1;
    }
    let tan = half / sum;
    2.0 * tan / (1.0 + tan * tan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_those_of_the_library() {
        for (name, table, i, bits) in [
            ("amplitude", &AMPLITUDE[..], 0, 0x3FF0_0000_0000_0000_u64),
            ("amplitude", &AMPLITUDE, 777, 0x3F21_14B3_BD2A_FE09),
            ("amplitude", &AMPLITUDE, 1440, 0x3E70_EFE7_E626_159A),
            ("frequency", &FREQUENCY, 1, 0x401B_8411_50BB_73C3),
            ("frequency", &FREQUENCY, 701, 0x4024_9D16_9405_0A53),
            ("concave", &CONCAVE, 64, 0x3FC0_3CEF_EA42_1667),
            ("convex", &CONVEX, 64, 0x3FEC_081C_66CD_E4A2),
            ("pan", &PAN, 500, 0x3FE6_9C12_6EB5_2452),
            ("pan", &PAN, 1001, 0x3FF0_0000_0000_0000),
        ] {
            assert_eq!(table[i].to_bits(), bits, "{name} {i}");
        }
    }
}
