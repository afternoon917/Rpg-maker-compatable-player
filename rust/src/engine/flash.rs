//! Flashes of the screen and of characters: `src/flash.h`.

use crate::gfx::color::Color;

/// `MakeColor`: red, green, blue and `level` are from 0 to 31.
pub fn color(parts: [i32; 3], level: f64) -> Color {
    if level <= 0.0 {
        return Color::default();
    }
    let [red, green, blue] = parts.map(|part| part.wrapping_mul(8) as u8);
    Color::new(red, green, blue, (level * 8.0) as i32 as u8)
}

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
