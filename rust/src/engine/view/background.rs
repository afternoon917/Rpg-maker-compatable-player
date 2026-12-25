//! What is behind a battle: `src/background.cpp`.

use std::rc::Rc;

use super::cache;
use crate::engine::game::Game;
use crate::engine::output;
use crate::engine::scene_menu::{MENU_HEIGHT, MENU_WIDTH};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;
use crate::gfx::opacity::Opacity;
use crate::lcf::{self, Terrain};

#[derive(Default)]
pub struct Background {
    /// A picture for battles, or the frame that is behind `front`
    image: Option<Rc<Bitmap>>,
    /// The frame in front of `image`, only of terrains
    front: Option<Rc<Bitmap>>,
    pub tone: Tone,
    /// Speed and position of each of them, to the right and down
    scroll: Scroll,
    front_scroll: Scroll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Scroll {
    speed: (i32, i32),
    /// `bg_x` and `bg_y`: their own unit, see `Update` and `Scale`
    at: (i32, i32),
}

impl Background {
    /// `Background(name)`, from the folder `Backdrop`
    pub fn from_name(game: &Game, name: &str) -> Self {
        // A program that ends loads nothing any more
        let is_loaded = !name.is_empty() && !game.exit_flag;
        Self {
            image: is_loaded.then(|| cache::backdrop(game, name)),
            ..Self::default()
        }
    }

    pub fn from_terrain(game: &Game, terrain_id: i32) -> Self {
        let Some(terrain) = lcf::element(&game.env.db.terrains, terrain_id) else {
            output::warning(format_args!("Background: Invalid terrain ID {terrain_id}"));
            return Self::default();
        };
        let has_picture = terrain.background_type == Terrain::BG_ASSOCIATION_BACKGROUND;
        if has_picture && !terrain.background_name.is_empty() {
            return Self::from_name(game, &terrain.background_name);
        }

        let mut background = Self::default();
        let speed = |is_scrolling, speed| if is_scrolling { speed } else { 0 };
        if !terrain.background_a_name.is_empty() {
            if !game.exit_flag {
                background.image = Some(cache::frame(game, &terrain.background_a_name, false));
            }
            background.scroll.speed = (
                speed(
                    terrain.background_a_scrollh,
                    terrain.background_a_scrollh_speed,
                ),
                speed(
                    terrain.background_a_scrollv,
                    terrain.background_a_scrollv_speed,
                ),
            );
        }
        if terrain.background_b && !terrain.background_b_name.is_empty() {
            if !game.exit_flag {
                background.front = Some(cache::frame(game, &terrain.background_b_name, true));
            }
            background.front_scroll.speed = (
                speed(
                    terrain.background_b_scrollh,
                    terrain.background_b_scrollh_speed,
                ),
                speed(
                    terrain.background_b_scrollv,
                    terrain.background_b_scrollv_speed,
                ),
            );
        }
        background
    }

    pub fn update(&mut self) {
        self.scroll.update();
        self.front_scroll.update();
    }

    pub fn draw(&self, game: &Game, dst: &mut Bitmap) {
        let env = &game.env;
        let mut rect = dst.rect();
        // One that is smaller than the screen is in its middle
        if let Some(image) = self.image.as_ref().or(self.front.as_ref()) {
            if image.width() < env.screen_width {
                rect.x += env.menu_offset.0;
                rect.width = MENU_WIDTH;
            }
            if image.height() < env.screen_height {
                rect.y += env.menu_offset.1;
                rect.height = MENU_HEIGHT;
            }
        }
        rect.x = rect.x.wrapping_add(game.screen.shake_offset_x());
        rect.y = rect.y.wrapping_add(game.screen.shake_offset_y());

        let images = [(&self.image, self.scroll), (&self.front, self.front_scroll)];
        for (image, scroll) in images {
            if let Some(image) = image {
                let origin = scroll.origin();
                dst.tiled_blit(origin, &image.rect(), image, &rect, Opacity::OPAQUE);
            }
        }
        dst.tone(self.tone);
    }
}

impl Scroll {
    fn update(&mut self) {
        // Sic: a speed to the other side goes to the same side
        let step = |speed: i32| match speed {
            0 => 0,
            speed => 2i32.wrapping_shl(speed.unsigned_abs()),
        };
        self.at.0 = self.at.0.wrapping_add(step(self.speed.0));
        self.at.1 = self.at.1.wrapping_add(step(self.speed.1));
    }

    /// `Scale` of the position: which pixel of the image is the first one
    fn origin(self) -> (i32, i32) {
        let pixels = |at: i32| (at / 64).wrapping_neg();
        (pixels(self.at.0), pixels(self.at.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_scroll_faster_with_each_step_of_the_speed() {
        let mut scroll = Scroll {
            speed: (3, -5),
            at: (0, 0),
        };
        for _ in 0..10 {
            scroll.update();
        }
        assert_eq!(scroll.at, (160, 640));
        assert_eq!(scroll.origin(), (-2, -10));
    }
}
