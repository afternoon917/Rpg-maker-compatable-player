//! One step of a flash: `src/flash.h`.

/// Fades `level` out during the rest of `time_left` frames.
pub fn update(level: &mut f64, time_left: &mut i32) {
    update_continuous(level, time_left, false, 0, 0);
}

/// With `continuous` the flash starts again with `period` and `saturation`.
pub fn update_continuous(
    level: &mut f64,
    time_left: &mut i32,
    continuous: bool,
    period: i32,
    saturation: i32,
) {
    if *level <= 0.0 && !continuous {
        return;
    }
    if *time_left > 0 {
        *level -= *level / f64::from(*time_left);
        *time_left -= 1;
    }
    if *time_left <= 0 {
        *time_left = 0;
        *level = 0.0;
        if continuous {
            *time_left = period;
            *level = f64::from(saturation);
        }
    }
}
