//! Pictures of the game as files beside the saved games: `TakeScreenshot` of `src/output.cpp`.

use std::time::{SystemTime, UNIX_EPOCH};

use super::game::Game;
use super::output;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::png;

/// Writes what is on the screen into the next free file. The original also says nothing when
/// that fails.
pub fn take(game: &Game, picture: &Bitmap, is_automatic: bool) {
    let settings = &game.player_settings;
    let save = &game.files.save;
    let start = first_part(is_automatic, settings.screenshot_timestamp);
    let mut names = (0..).map(|number| format!("{start}_{number}.png"));
    let mut name = names.next().unwrap_or_default();
    if settings.screenshot_timestamp {
        name = format!("{start}.png");
    }
    while save.find(&name).is_some() {
        name = names.next().unwrap_or_default();
    }
    output::debug(format_args!("Saving Screenshot {name}"));
    let scale = settings.screenshot_scale.clamp(1, 24) as usize;
    let result = png::write(picture, scale).and_then(|bytes| save.write(&name, &bytes));
    if let Err(error) = result {
        output::debug(format_args!("{name} cannot be written: {error}"));
    }
}

/// A name for the settings
pub fn sample_name(is_automatic: bool, has_time: bool) -> String {
    let start = first_part(is_automatic, has_time);
    let number = if has_time { "" } else { "_0" };
    format!("{start}{number}.png")
}

/// `GetScreenshotName`. The time is that of UTC, not the local one.
fn first_part(is_automatic: bool, has_time: bool) -> String {
    let mut name = String::from(if is_automatic { "auto" } else { "screenshot" });
    if has_time {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        name.push('_');
        name += &date_and_time(now.map_or(0, |time| time.as_secs()));
    }
    name
}

/// `%Y%m%d_%H%M%S`
fn date_and_time(seconds: u64) -> String {
    let (days, second) = (seconds / 86400, seconds % 86400);
    // From days since 1970 to the calendar, in eras of 400 years that begin in March
    let days = days + 719_468;
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = match month_from_march {
        0..=9 => month_from_march + 3,
        _ => month_from_march - 9,
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
    format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_names() {
        assert_eq!(date_and_time(0), "19700101_000000");
        assert_eq!(date_and_time(951_827_696), "20000229_123456");
    }
}
