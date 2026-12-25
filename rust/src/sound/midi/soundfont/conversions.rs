//! Conversions between the units of a soundfont: cents, timecents and centibels. From
//! FluidSynth 2.6.4 (`src/utils/fluid_conv.c`), Copyright (C) 2003 Peter Hanappe and others,
//! LGPL 2.1 or later.

use std::f64::consts::LN_2;
use std::hint::black_box;

use super::tables::{AMPLITUDE, CONCAVE, CONVEX, FREQUENCY, PAN};

/// `pow` of the C library. The compiler would replace it with `exp2` or `exp10`, whose results
/// differ in the last digit, if it knew the base.
fn power(base: f64, exponent: f64) -> f64 {
    black_box(base).powf(exponent)
}

/// `fluid_clip`: what is not a number becomes the lowest value.
pub fn clip(value: f64, min: f64, max: f64) -> f64 {
    if value > min {
        if value < max { value } else { max }
    } else {
        min
    }
}

/// `fluid_ct2hz_real`: absolute cents to Hz, whole cents only
pub fn frequency(cents: f64) -> f64 {
    const LIMIT: f64 = 32.0 * 1200.0 - 300.0 - 1.0;
    // 300 cents more, so that a power of two comes out for the A of the lowest octave
    let cents = clip(cents, -LIMIT, LIMIT) as i32 + 300;
    let (octave, cents) = (cents.div_euclid(1200), cents.rem_euclid(1200));
    let factor = f64::from(1_u32 << (octave.unsigned_abs() & 31));
    let base = FREQUENCY[cents as usize];
    if octave < 0 {
        base / factor
    } else {
        factor * base
    }
}

/// `fluid_ct2hz`: only frequencies that can be heard
pub fn audible_frequency(cents: f64) -> f64 {
    frequency(cents.clamp(1500.0, 13500.0))
}

/// `fluid_hz2ct`
pub fn cents(frequency: f64) -> f64 {
    6900.0 + (1200.0 / LN_2) * (frequency / 440.0).ln()
}

/// `fluid_cb2amp`: an attenuation in centibels to an amplitude. Below 0 it amplifies.
pub fn amplitude(centibels: f64) -> f64 {
    if centibels < 0.0 {
        return power(10.0, centibels / -200.0);
    }
    AMPLITUDE.get(centibels as usize).copied().unwrap_or(0.0)
}

/// `fluid_tc2sec_delay`, also for the hold time: timecents to seconds
pub fn delay_seconds(timecents: f64) -> f64 {
    seconds_up_to(timecents, 5000.0)
}

/// `fluid_tc2sec_attack` and `fluid_tc2sec_release`
pub fn seconds(timecents: f64) -> f64 {
    seconds_up_to(timecents, 8000.0)
}

fn seconds_up_to(timecents: f64, max: f64) -> f64 {
    if timecents <= -32768.0 {
        return 0.0;
    }
    unlimited_seconds(timecents.clamp(-12000.0, max))
}

/// `fluid_tc2sec`
pub fn unlimited_seconds(timecents: f64) -> f64 {
    power(2.0, timecents / 1200.0)
}

/// `fluid_sec2tc`
pub fn timecents(seconds: f64) -> f64 {
    if seconds <= 0.0 {
        return -32768.0;
    }
    ((1200.0 / LN_2) * seconds.ln()).max(-32768.0)
}

/// `fluid_pan`: the amplitude of the side to that a `position` of 500 belongs
pub fn pan(position: f64) -> f64 {
    if position <= -500.0 {
        0.0
    } else if position >= 500.0 {
        1.0
    } else {
        PAN[(position as i32 + 500) as usize]
    }
}

/// `fluid_concave`: for `value` from 0 to 127, the result from 0 to 1
pub fn concave(value: f64) -> f64 {
    interpolate(&CONCAVE, value)
}

/// `fluid_convex`
pub fn convex(value: f64) -> f64 {
    interpolate(&CONVEX, value)
}

fn interpolate(curve: &[f64; 128], value: f64) -> f64 {
    if value < 0.0 {
        return 0.0;
    }
    let i = value as usize;
    if i >= 127 {
        return curve[127];
    }
    curve[i] + (curve[i + 1] - curve[i]) * (value - i as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_of_notes() {
        assert_eq!(frequency(6900.0), 440.0);
        assert_eq!(frequency(5700.0), 220.0);
        assert_eq!(frequency(-300.0), 6.875);
        assert_eq!(frequency(-1500.0), 3.4375);
        assert!(frequency(1e12) > 1e9);
        // The lowest value is 32 octaves down, but the library shifts by 0 instead of 32 bits.
        assert_eq!(frequency(-1e12), FREQUENCY[601]);
        assert_eq!(frequency(f64::NAN), FREQUENCY[601]);
        assert_eq!(audible_frequency(20000.0), frequency(13500.0));
    }

    #[test]
    fn attenuation() {
        assert_eq!(amplitude(0.0), 1.0);
        assert_eq!(amplitude(-200.0), 10.0);
        assert_eq!(amplitude(1441.0), 0.0);
        assert_eq!(amplitude(200.9), amplitude(200.0));
    }

    #[test]
    fn times() {
        assert_eq!(seconds(-40000.0), 0.0);
        assert_eq!(seconds(1200.0), 2.0);
        assert_eq!(delay_seconds(9000.0), delay_seconds(5000.0));
        assert_eq!(timecents(2.0), 1200.0);
        assert_eq!(timecents(0.0), -32768.0);
    }

    #[test]
    fn curves_have_no_step_at_their_ends() {
        assert_eq!(concave(-1.0), 0.0);
        assert_eq!(convex(500.0), 1.0);
        assert_eq!(concave(63.5), (CONCAVE[63] + CONCAVE[64]) / 2.0);
        assert_eq!((pan(-500.0), pan(500.0)), (0.0, 1.0));
    }
}
