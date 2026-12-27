//! Where the picture is in the window: `UpdateDisplay` of `src/platform/sdl/sdl3_ui.cpp`.

use crate::engine::player_settings::{Scaling, VideoSettings};
use crate::gfx::rect::Rect;

/// The part of the window that shows the picture, both with their width and height in pixels.
/// It can be larger than the window.
///
/// `at_top` is for a phone that is held upright: the buttons are below the picture.
pub fn place_picture(
    window: (i32, i32),
    picture: (i32, i32),
    config: &VideoSettings,
    at_top: bool,
) -> Rect {
    let part = |size: i32| (f64::from(size) * f64::from(config.screen_scale) / 100.0) as i32;
    let (width, height) = (part(window.0), part(window.1));
    let border = ((window.0 - width) / 2, (window.1 - height) / 2);
    let is_limited_by_width = picture.0 as f32 / picture.1 as f32 > width as f32 / height as f32;
    let mut scale = if is_limited_by_width {
        width as f32 / picture.0 as f32
    } else {
        height as f32 / picture.1 as f32
    };
    if config.scaling == Scaling::Integer {
        // The original shows nothing in a window that is too small
        scale = scale.floor().max(1.0);
    }

    let mut rect = Rect {
        x: 0,
        y: 0,
        width: (picture.0 as f32 * scale).ceil() as i32,
        height: (picture.1 as f32 * scale).ceil() as i32,
    };
    if config.scaling != Scaling::Integer {
        // Without errors of rounding
        if is_limited_by_width {
            rect.width = width;
        } else {
            rect.height = height;
        }
    }
    rect.x = (width - rect.width) / 2 + border.0;
    rect.y = (height - rect.height) / 2 + border.1;
    if at_top && is_limited_by_width && config.scaling != Scaling::Integer {
        rect.y = 0;
    }
    if config.stretch {
        rect.x = border.0;
        rect.width = width;
    }
    rect
}

/// `ProcessMouseMotionEvent`: a place in the window as pixels of the picture, which is shown in
/// `place`. Next to the picture the numbers are too small or too large. `None` as long as
/// nothing was shown.
pub fn position_in_picture(
    window: (f32, f32),
    place: Rect,
    picture: (i32, i32),
) -> Option<(i32, i32)> {
    if place.width == 0 || place.height == 0 {
        return None;
    }
    let part = |at: f32, start: i32, size: i32, pixels: i32| {
        ((at - start as f32) * pixels as f32 / size as f32) as i32
    };
    Some((
        part(window.0, place.x, place.width, picture.0),
        part(window.1, place.y, place.height, picture.1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::player_settings::PlayerSettings;

    fn place(window: (i32, i32), change: impl Fn(&mut VideoSettings)) -> [i32; 4] {
        let mut config = PlayerSettings::default().video;
        change(&mut config);
        let rect = place_picture(window, (320, 240), &config, true);
        [rect.x, rect.y, rect.width, rect.height]
    }

    #[test]
    fn the_picture_is_as_large_as_possible() {
        assert_eq!(place((1080, 2400), |_| {}), [0, 0, 1080, 810]);
        assert_eq!(place((2400, 1080), |_| {}), [480, 0, 1440, 1080]);
        assert_eq!(place((640, 480), |_| {}), [0, 0, 640, 480]);
        let rect = place_picture(
            (1080, 2400),
            (320, 240),
            &PlayerSettings::default().video,
            false,
        );
        assert_eq!(rect.y, 795);
    }

    #[test]
    fn touches_become_pixels() {
        let at = |x, y| position_in_picture((x, y), Rect::new(480, 0, 1440, 1080), (320, 240));
        assert_eq!(at(480.0, 0.0), Some((0, 0)));
        assert_eq!(at(484.4, 4.5), Some((0, 1)));
        assert_eq!(at(1919.0, 1079.0), Some((319, 239)));
        // Beside the picture; what is less than a pixel away is 0
        assert_eq!(at(0.0, 540.0), Some((-106, 120)));
        assert_eq!(at(476.0, 0.0), Some((0, 0)));
        assert_eq!(at(2399.0, 0.0), Some((426, 0)));
        let nothing = Rect::new(0, 0, 0, 0);
        assert_eq!(position_in_picture((5.0, 5.0), nothing, (320, 240)), None);
    }

    #[test]
    fn whole_multiples() {
        let integer = |config: &mut VideoSettings| config.scaling = Scaling::Integer;
        assert_eq!(place((1080, 2400), integer), [60, 840, 960, 720]);
        assert_eq!(place((2400, 1080), integer), [560, 60, 1280, 960]);
        assert_eq!(place((300, 200), integer), [-10, -20, 320, 240]);
    }

    #[test]
    fn stretched_and_scaled() {
        assert_eq!(
            place((2400, 1080), |config| config.stretch = true),
            [0, 0, 2400, 1080]
        );
        let half = |config: &mut VideoSettings| config.screen_scale = 50;
        assert_eq!(place((2400, 1080), half), [840, 270, 720, 540]);
        let larger = |config: &mut VideoSettings| config.screen_scale = 150;
        assert_eq!(place((640, 480), larger), [-160, -120, 960, 720]);
    }
}
