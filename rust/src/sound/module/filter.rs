//! `src/filter.c`: the resonant filter of Impulse Tracker. After a public domain version by
//! Olivier Lapicque.

use super::tables::RESONANCE;

/// `libxmp_filter_setup`: the three coefficients, with 22 bits after the point
pub fn setup(rate: i32, cutoff: i32, resonance: i32) -> (i32, i32, i32) {
    let fs = rate as f32;
    let cutoff = cutoff.clamp(0, 255);
    let resonance = resonance.clamp(0, 255);
    let mut fc = 110.0f32 * 2.0f32.powf(cutoff as f32 * (128.0 / (24.0 * 256.0)) + 0.25);
    if fc > fs / 2.0 {
        fc = fs / 2.0;
    }
    // As in C, parts of these are computed with 32 and parts with 64 bits
    let pi = std::f32::consts::PI;
    let r = (f64::from(fs) / (2.0 * f64::from(pi) * f64::from(fc))) as f32;
    let table = RESONANCE[(resonance >> 1) as usize];
    let d = (f64::from(table) * (f64::from(r) + 1.0) - 1.0) as f32;
    let e = r * r;
    let below = 1.0 + f64::from(d) + f64::from(e);
    let fg = (1.0 / below) as f32;
    let fb0 = (f64::from(d + e + e) / below) as f32;
    let fb1 = (f64::from(-e) / below) as f32;
    let scale = (1 << 22) as f32;
    (
        (fg * scale) as i32,
        (fb0 * scale) as i32,
        (fb1 * scale) as i32,
    )
}
