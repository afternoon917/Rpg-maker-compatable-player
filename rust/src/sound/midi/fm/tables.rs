//! What is computed once: the waves, the envelope and the tables of the chip that is imitated.
//!
//! From the FM MIDI synthesizer by yuno (`midisynth.cpp`, 2003-2006, BSD 3-clause, the license is
//! in [`super`]) as it is part of EasyRPG Player.
//!
//! The last bit of a `pow` matters here. With a constant base the compiler may call `exp2` or
//! `exp10` in its place, which the original does not do. [`power`] hides the base.

use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::LazyLock;

pub(super) const SINE_SIZE: usize = 4096;
pub(super) const LOG_SIZE: usize = 4096;
pub(super) const VIBRATO_SIZE: usize = 16384;

/// `LOGTABLE_FACTOR`: entries of [`Tables::log`] for one power of ten, which is `log10(32767)`
const LOG_FACTOR: f64 = LOG_SIZE as f64 / 4.515_436_681_141_699;

pub(super) struct Tables {
    /// One wave from -32767 to 32767
    pub sine: [i16; SINE_SIZE],
    /// From the logarithm of a level back to the level
    pub log: [u16; LOG_SIZE],
    /// Change of the frequency, in 1/65536, for a change of the pitch from -128/12 to 128/12
    /// octaves
    pub vibrato: [i32; VIBRATO_SIZE],
    /// The highest level of each total level
    pub total_level: [u32; 128],
    /// The logarithm of the level where the sustain begins, by sustain and total level
    pub sustain_level: [[u32; 128]; 16],
    /// By rate and total level: what a second adds to the level
    pub attack: [[f64; 128]; 64],
    /// By rate and total level: what a second takes from the logarithm of the level
    pub release: [[f64; 128]; 64],
    /// What each `AMS` takes from the level, in 1/128
    pub ams: [i32; 4],
}

pub(super) static TABLES: LazyLock<Tables> = LazyLock::new(Tables::new);

pub(super) fn power(base: f64, exponent: f64) -> f64 {
    black_box(base).powf(exponent)
}

/// The logarithm of a level, on the scale of [`Tables::log`]
pub(super) fn log_level(level: f64) -> u32 {
    (65536.0 * LOG_FACTOR * level.log10()) as u32
}

impl Tables {
    fn new() -> Self {
        let level = |t: usize| 32767.0 * power(10.0, t as f64 * -0.75 / 10.0);
        let total_level: [u32; 128] = std::array::from_fn(|t| (level(t) as u32).max(1));
        let sustain_level = std::array::from_fn(|s| {
            std::array::from_fn(|t| {
                let x = level(t) * power(10.0, s as f64 * -3.0 / 10.0);
                if x <= 1.0 { 0 } else { log_level(x) }
            })
        });
        let attack = std::array::from_fn(|x| {
            let time = 15.3262 * power(10.0, x as f64 * -0.75 / 10.0);
            std::array::from_fn(|t| f64::from(total_level[t]) / time)
        });
        let release = std::array::from_fn(|x| {
            let time = 211.84 * power(10.0, x as f64 * -0.75 / 10.0);
            std::array::from_fn(|t| {
                65536.0 * LOG_FACTOR * 48.0 / 10.0 * f64::from(total_level[t]) / 32767.0 / time
            })
        });
        let ams = [-1.44, -5.9, -11.8].map(|db| (128.0 - 128.0 * power(10.0, db / 10.0)) as i32);
        Self {
            sine: std::array::from_fn(|i| {
                (32767.0 * (i as f64 * 2.0 * PI / SINE_SIZE as f64).sin()) as i16
            }),
            log: std::array::from_fn(|i| power(10.0, i as f64 / LOG_FACTOR) as u16),
            vibrato: std::array::from_fn(|i| {
                let octaves = (i as f64 / VIBRATO_SIZE as f64 - 0.5) * 256.0 / 12.0;
                ((power(2.0, octaves) - 1.0) * 65536.0) as i32
            }),
            total_level,
            sustain_level,
            attack,
            release,
            ams: [0, ams[0], ams[1], ams[2]],
        }
    }
}

/// How much faster the envelope of a key runs, for each `KS`: `keyscale_table`
#[rustfmt::skip]
pub(super) const KEY_SCALE: [[u8; 128]; 4] = [
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2,
        2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
        3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
        3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4,
        4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5,
        5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
        7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
        7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2,
        2, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5,
        6, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 8, 8, 8, 8,
        8, 8, 8, 8, 8, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 10,
        10, 11, 11, 11, 12, 12, 12, 12, 12, 12, 12, 12, 12, 13, 13, 13,
        14, 14, 14, 14, 14, 14, 14, 14, 14, 15, 15, 15, 15, 15, 15, 15,
        15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 1, 1, 2, 2, 3, 4, 4, 4, 4, 4, 4, 4, 5,
        5, 6, 6, 7, 8, 8, 8, 8, 8, 8, 8, 9, 9, 10, 10, 11,
        12, 12, 12, 12, 12, 12, 12, 13, 13, 14, 14, 15, 16, 16, 16, 16,
        16, 16, 16, 17, 17, 18, 18, 19, 20, 20, 20, 20, 20, 20, 20, 21,
        21, 22, 22, 23, 24, 24, 24, 24, 24, 24, 24, 25, 25, 26, 26, 27,
        28, 28, 28, 28, 28, 28, 28, 29, 29, 30, 30, 31, 31, 31, 31, 31,
        31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31,
    ],
];

/// Hertz that are added to the frequency of a key, for `DT` 0 to 3. 4 to 7 take them away.
/// The original gives only 120 keys for `DT` 2, which leaves the eight highest at 0.
#[rustfmt::skip]
pub(super) const DETUNE: [[f32; 128]; 4] = [
    [0.0; 128],
    [
        0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000,
        0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000,
        0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000,
        0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053,
        0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053,
        0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106,
        0.106, 0.106, 0.106, 0.159, 0.159, 0.159, 0.159, 0.159,
        0.212, 0.212, 0.212, 0.212, 0.212, 0.212, 0.212, 0.212,
        0.212, 0.212, 0.212, 0.264, 0.264, 0.264, 0.264, 0.264,
        0.264, 0.264, 0.264, 0.317, 0.317, 0.317, 0.317, 0.370,
        0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423,
        0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423,
        0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423,
        0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423,
    ],
    [
        0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000,
        0.000, 0.000, 0.000, 0.000, 0.000, 0.053, 0.053, 0.053,
        0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053, 0.053,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.159, 0.159, 0.159,
        0.212, 0.212, 0.212, 0.212, 0.212, 0.212, 0.212, 0.212,
        0.212, 0.212, 0.212, 0.264, 0.264, 0.264, 0.264, 0.264,
        0.264, 0.264, 0.264, 0.317, 0.317, 0.317, 0.317, 0.370,
        0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423, 0.423,
        0.423, 0.476, 0.476, 0.529, 0.582, 0.582, 0.582, 0.582,
        0.582, 0.582, 0.582, 0.635, 0.635, 0.688, 0.688, 0.741,
        0.846, 0.846, 0.846, 0.846, 0.846, 0.846, 0.846, 0.846,
        0.846, 0.846, 0.846, 0.846, 0.846, 0.846, 0.846, 0.846,
        0.846, 0.846, 0.846, 0.846, 0.846, 0.846, 0.846, 0.846,
        0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000,
    ],
    [
        0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000,
        0.000, 0.000, 0.000, 0.000, 0.000, 0.106, 0.106, 0.106,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106,
        0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.106, 0.159,
        0.159, 0.159, 0.159, 0.159, 0.212, 0.212, 0.212, 0.212,
        0.212, 0.212, 0.212, 0.212, 0.212, 0.212, 0.212, 0.264,
        0.264, 0.264, 0.264, 0.264, 0.264, 0.264, 0.264, 0.317,
        0.317, 0.317, 0.317, 0.370, 0.423, 0.423, 0.423, 0.423,
        0.423, 0.423, 0.423, 0.423, 0.423, 0.476, 0.476, 0.529,
        0.582, 0.582, 0.582, 0.582, 0.582, 0.582, 0.582, 0.635,
        0.635, 0.688, 0.688, 0.741, 0.846, 0.846, 0.846, 0.846,
        0.846, 0.846, 0.846, 0.899, 0.899, 1.005, 1.005, 1.058,
        1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164,
        1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164,
        1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164,
        1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164, 1.164,
    ],
];
