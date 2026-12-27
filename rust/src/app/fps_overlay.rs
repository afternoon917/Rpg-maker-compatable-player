//! Speed of the program in the corners of the picture: `src/fps_overlay.cpp`.

use std::time::Duration;

use super::clock::Clock;
use crate::engine::env::FPS;
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::player_settings::ShowFps;
use crate::engine::text_draw;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::gfx::opacity::Opacity;

const REFRESH_FREQUENCY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct FpsOverlay {
    /// Pictures and frames of the game in a second, as they were at `last_refresh`
    fps: i32,
    target_fps: u32,
    last_refresh: Option<Duration>,
    /// What was drawn since then: a new font of the game waits for the next refresh.
    fps_image: Option<Bitmap>,
    speed: u32,
    /// The same for `speed`, until that changes
    speed_image: Option<Bitmap>,
}

impl FpsOverlay {
    /// For a clock that begins at 0: it shows 0 in the first second.
    pub fn since_zero() -> Self {
        Self {
            last_refresh: Some(Duration::ZERO),
            ..Default::default()
        }
    }

    /// Once in each picture
    pub fn update(&mut self, clock: &Clock) {
        let now = clock.frame_time();
        let is_old = |last| now.saturating_sub(last) >= REFRESH_FREQUENCY;
        if self.last_refresh.is_none_or(is_old) {
            self.last_refresh = Some(now);
            self.fps = clock.fps().round() as i32;
            self.target_fps = clock.target_fps();
            self.fps_image = None;
        }
    }

    /// After `view::draw`, on the picture itself: a transition begins with what the player sees.
    /// `speed` is that of the fast forward, 1 without. It is always shown.
    ///
    /// In the first second the original has no font of the game: it draws before it loads one.
    pub fn draw(&mut self, game: &mut Game, speed: u32) {
        if std::mem::replace(&mut self.speed, speed) != speed {
            self.speed_image = None;
        }
        let shows_fps = game.player_settings.video.fps != ShowFps::Off;
        let font = Font::built_in(&game.env, &game.system.data);
        let Some(dst) = game.view.screen_mut() else {
            return;
        };
        if shows_fps {
            if self.fps_image.is_none() {
                let mut text = format!("FPS: {}", self.fps);
                if ![0, FPS as u32].contains(&self.target_fps) {
                    text += &format!(" | TPS: {}", self.target_fps);
                }
                self.fps_image = image(&font, &text);
            }
            if let Some(text) = &self.fps_image {
                dst.blit(1, 2, text, &text.rect(), Opacity::OPAQUE);
            }
        }
        if speed > 1 {
            if self.speed_image.is_none() {
                self.speed_image = image(&font, &format!("> x{speed}"));
            }
            if let Some(text) = &self.speed_image {
                let x = dst.width() - text.width() - 1;
                dst.blit(x, 2, text, &text.rect(), Opacity::OPAQUE);
            }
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
