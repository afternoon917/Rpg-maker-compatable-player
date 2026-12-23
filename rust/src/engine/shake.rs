//! One step of shaking: `src/shake.h`.

use std::f64::consts::PI;

/// The time of a shake without an end
pub const CONTINUOUS_TIME: i32 = 65535;

/// `NextPosition`: a sine wave, but not further than speed and strength allow for one step.
fn next_position(strength: i32, speed: i32, time_left: i32, position: i32) -> i32 {
    let amplitude = strength.wrapping_mul(2).wrapping_add(1);
    let phase = (time_left.wrapping_mul(4)).wrapping_mul(speed.wrapping_add(2)) % 256;
    let wanted = -(f64::from(amplitude) * (f64::from(phase) * PI / 128.0).sin()) as i32;
    let step = speed.wrapping_mul(amplitude) / 8 + 1;
    let (min, max) = (position.wrapping_sub(step), position.wrapping_add(step));
    // Not i32::clamp: the speed can be negative
    if wanted < min {
        min
    } else if wanted > max {
        max
    } else {
        wanted
    }
}

pub fn update(
    position: &mut i32,
    time_left: &mut i32,
    strength: i32,
    speed: i32,
    continuous: bool,
) {
    if *time_left <= 0 {
        return;
    }
    *time_left -= 1;
    if *time_left == 0 && continuous {
        *time_left = CONTINUOUS_TIME;
    }
    *position = match *time_left {
        0 => 0,
        time_left => next_position(strength, speed, time_left, *position),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::fnv1a;

    /// The sums are those of `Shake::Update` in the original.
    #[test]
    fn positions() {
        let mut bytes = Vec::new();
        for (strength, speed) in (-1..=10).flat_map(|a| (-3..=10).map(move |b| (a, b))) {
            let (mut position, mut time) = (0, 100);
            for _ in 0..120 {
                update(&mut position, &mut time, strength, speed, false);
                bytes.extend([position, time].into_iter().flat_map(i32::to_le_bytes));
            }
        }
        assert_eq!(fnv1a(&bytes), 0x6bca_4c14_dfea_9bfa);

        // It begins again after 18 minutes
        bytes.clear();
        let (mut position, mut time) = (0, CONTINUOUS_TIME);
        for frame in 0..65600 {
            update(&mut position, &mut time, 9, 7, true);
            if frame > 65500 {
                bytes.extend([position, time].into_iter().flat_map(i32::to_le_bytes));
            }
        }
        assert_eq!(fnv1a(&bytes), 0x9d33_3471_1b4f_d151);
    }
}
