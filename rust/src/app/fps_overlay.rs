//! Speed of the program in the corners of the picture: `src/fps_overlay.cpp`.

use std::time::Duration;

use super::clock::Clock;
use crate::engine::font::Font;
use crate::engine::text_draw;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::gfx::opacity::Opacity;

const REFRESH_FREQUENCY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct FpsOverlay {
    /// Pictures in a second, as they were at `last_refresh`
    fps: i32,
    last_refresh: Option<Duration>,
}

impl FpsOverlay {
    /// With a fixed number, for the headless program, which has no clock
    pub fn fixed(fps: i32) -> Self {
        Self {
            fps,
            last_refresh: None,
        }
    }

    /// Once in each picture
    pub fn update(&mut self, clock: &Clock) {
        let now = clock.frame_time();
        let is_old = |last| now.saturating_sub(last) >= REFRESH_FREQUENCY;
        if self.last_refresh.is_none_or(is_old) {
            self.last_refresh = Some(now);
            self.fps = clock.fps().round() as i32;
        }
    }

    /// `speed` is that of the fast forward, 1 without. It is always shown.
    pub fn draw(&self, dst: &mut Bitmap, font: &Font, shows_fps: bool, speed: u32) {
        if shows_fps && let Some(text) = image(font, &format!("FPS: {}", self.fps)) {
            dst.blit(1, 2, &text, &text.rect(), Opacity::OPAQUE);
        }
        if speed > 1
            && let Some(text) = image(font, &format!("> x{speed}"))
        {
            let x = dst.width() - text.width() - 1;
            dst.blit(x, 2, &text, &text.rect(), Opacity::OPAQUE);
        }
    }
}

/// White on half black
fn image(font: &Font, text: &str) -> Option<Bitmap> {
    let size = text_draw::size(font, text);
    let mut image = Bitmap::new(size.width + 1, size.height - 1, true)?;
    image.fill(Color::new(0, 0, 0, 128));
    text_draw::draw_color(&mut image, 1, 0, font, Color::new(255, 255, 255, 255), text);
    Some(image)
}
