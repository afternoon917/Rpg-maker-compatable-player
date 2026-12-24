//! The panorama: `src/plane.cpp`.

use std::rc::Rc;

use crate::engine::game::Game;
use crate::engine::map::{self, TILE_SIZE};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// An image that is repeated over the whole screen.
#[derive(Default)]
pub struct Plane {
    bitmap: Option<Rc<Bitmap>>,
    /// The image with this tone
    tinted: Option<(Tone, Bitmap)>,
    pub tone: Tone,
    pub ox: i32,
    pub oy: i32,
    pub render_ox: i32,
    pub render_oy: i32,
}

impl Plane {
    pub fn set_bitmap(&mut self, bitmap: Option<Rc<Bitmap>>) {
        self.bitmap = bitmap;
        self.tinted = None;
    }

    /// `Plane::Draw`: also with the shaking of the screen.
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let Some(bitmap) = &self.bitmap else {
            return;
        };
        let image = match self.tone {
            Tone::NEUTRAL => bitmap,
            tone => match tint(&mut self.tinted, bitmap, tone) {
                Some(tinted) => tinted,
                None => return,
            },
        };
        let (shake_x, shake_y) = (game.screen.shake_offset_x(), game.screen.shake_offset_y());
        let x = (self.ox.wrapping_neg()).wrapping_sub(self.render_ox);
        let y = (self.oy.wrapping_neg()).wrapping_sub(self.render_oy);

        let screen = dst.rect();
        let mut place = screen;
        let mut offset = shake_x;
        let is_loop = game.map.loop_horizontal();
        if !is_loop {
            // It is as wide as the map, which shaking moves away from the edge of the screen
            let left = (map::display_x(game).wrapping_neg() / TILE_SIZE).wrapping_add(shake_x);
            let width = (game.map.tiles_x() * TILE_SIZE).max(game.env.screen_width);
            let right = left.saturating_add(width).min(screen.width);
            place.x = left.max(0);
            place.width = right - place.x;
            if place.width <= 0 {
                return;
            }
            offset = offset.wrapping_add(place.x);
        }
        let pos = (x.wrapping_add(offset), y.wrapping_add(shake_y));
        dst.tiled_blit(pos, &image.rect(), image, &place, Opacity::OPAQUE);

        if !is_loop {
            // Nothing is beside of the map
            if offset < 0 && pos.0 < 0 {
                dst.clear_rect(&Rect::new(0, 0, offset.wrapping_neg(), screen.height));
            } else if place.width < game.env.screen_width {
                let width = game.env.screen_width - place.width;
                dst.clear_rect(&Rect::new(place.width, 0, width, screen.height));
            }
        }
    }
}

/// The image with the tone. It is kept until the tone or the image changes.
fn tint<'a>(
    tinted: &'a mut Option<(Tone, Bitmap)>,
    bitmap: &Bitmap,
    tone: Tone,
) -> Option<&'a Bitmap> {
    if tinted.as_ref().is_none_or(|(old, _)| *old != tone) {
        let old = tinted.take().map(|(_, image)| image);
        let mut image = match old {
            Some(mut image) => {
                image.clear();
                image
            }
            None => Bitmap::new(bitmap.width(), bitmap.height(), true)?,
        };
        image.tone_blit(0, 0, bitmap, &bitmap.rect(), tone, Opacity::OPAQUE);
        *tinted = Some((tone, image));
    }
    tinted.as_ref().map(|(_, image)| image)
}
