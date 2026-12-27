//! A picture somewhere on the screen: `src/sprite.cpp`, the base of characters, pictures,
//! battle animations and others.

use std::rc::Rc;

use super::cache;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::{Color, Tone};
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::gfx::transform::Effects;

/// What is in public fields can be changed at any time before the drawing.
pub struct Sprite {
    bitmap: Option<Rc<Bitmap>>,
    /// The part that is drawn. Inside of `sprite_rect`, relative to its corner.
    pub src_rect: Rect,
    /// `SetSpriteRect`: the part of the image that the sprite is about, such as one character of
    /// a charset. Effects are made for all of it, so that they can be used for each `src_rect`.
    pub sprite_rect: Rect,
    pub x: i32,
    pub y: i32,
    /// The point of `src_rect` that is at `x`, `y`
    pub ox: i32,
    pub oy: i32,
    /// `GetRenderOx`: moves everything when a small map is in the middle of a larger screen.
    pub render_ox: i32,
    pub render_oy: i32,
    pub visible: bool,
    pub tone: Tone,
    /// Lies over the image, with its alpha as the strength.
    pub flash: Color,
    pub flip_x: bool,
    pub flip_y: bool,
    /// The lowest rows of the image, for which the second opacity is
    pub bush_depth: i32,
    opacity: (i32, i32),
    /// Zoom, angle and waver
    pub effects: Effects,
    /// `SetDirty`: the image has other pixels than before.
    pub dirty: bool,
    /// The last image with effects and what it was made with
    prepared: Option<Prepared>,
    /// There is a new image since the last drawing, so `prepared` is out of date.
    bitmap_changed: bool,
}

struct Prepared {
    bitmap: Rc<Bitmap>,
    sprite_rect: Rect,
    tone: Tone,
    flash: Color,
    flip: (bool, bool),
}

impl Default for Sprite {
    fn default() -> Self {
        Self {
            bitmap: None,
            src_rect: Rect::default(),
            sprite_rect: Rect::default(),
            x: 0,
            y: 0,
            ox: 0,
            oy: 0,
            render_ox: 0,
            render_oy: 0,
            visible: true,
            tone: Tone::default(),
            flash: Color::default(),
            flip_x: false,
            flip_y: false,
            bush_depth: 0,
            opacity: (255, 128),
            effects: Effects::default(),
            dirty: false,
            prepared: None,
            bitmap_changed: false,
        }
    }
}

impl Sprite {
    /// With the whole image
    pub fn new(bitmap: Rc<Bitmap>) -> Self {
        let mut sprite = Self::default();
        sprite.set_bitmap(Some(bitmap));
        sprite
    }

    pub fn bitmap(&self) -> Option<&Rc<Bitmap>> {
        self.bitmap.as_ref()
    }

    /// To draw into the image. A new image with effects is only made when these change, or with
    /// `dirty`.
    pub fn bitmap_mut(&mut self) -> Option<&mut Bitmap> {
        self.bitmap.as_mut().map(Rc::make_mut)
    }

    /// Also shows the whole image again.
    pub fn set_bitmap(&mut self, bitmap: Option<Rc<Bitmap>>) {
        let rect = bitmap.as_ref().map(|bitmap| bitmap.rect());
        self.src_rect = rect.unwrap_or_default();
        self.sprite_rect = self.src_rect;
        self.bitmap = bitmap;
        self.bitmap_changed = true;
    }

    pub fn width(&self) -> i32 {
        self.src_rect.width
    }

    pub fn height(&self) -> i32 {
        self.src_rect.height
    }

    /// `GetOpacity`, without that of the rows in a bush
    pub fn opacity(&self) -> i32 {
        self.opacity.0
    }

    /// For the rows in a bush it is the half.
    pub fn set_opacity(&mut self, opacity: i32) {
        self.set_opacities(opacity, (opacity + 1) / 2);
    }

    pub fn set_opacities(&mut self, top: i32, bottom: i32) {
        self.opacity = (top, bottom);
    }

    /// `IsSpriteEffectActive`: whether [`Sprite::refresh_bitmap`] is another image.
    pub fn has_prepared_effects(&self) -> bool {
        self.tone != Tone::default() || self.flash.alpha != 0 || self.flip_x || self.flip_y
    }

    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let (top, bottom) = self.opacity;
        if self.src_rect.is_empty() || (top <= 0 && bottom <= 0) || self.is_outside(game) {
            return;
        }
        let Some(bitmap) = self.refresh_bitmap(game) else {
            return;
        };
        self.bitmap_changed = false;
        let mut rect = self.sprite_rect.sub_rect(&self.src_rect);
        if self.has_prepared_effects() {
            // It has only the part `sprite_rect`
            let (width, height) = (bitmap.width(), bitmap.height());
            if width <= 0 || height <= 0 {
                return;
            }
            rect.x %= width;
            rect.y %= height;
            if self.flip_x {
                rect.x = width - rect.x - rect.width;
            }
            if self.flip_y {
                rect.y = height - rect.y - rect.height;
            }
        }
        let origin = (
            self.ox.wrapping_sub(self.render_ox),
            self.oy.wrapping_sub(self.render_oy),
        );
        let opacity = Opacity::split(top, bottom, self.bush_depth);
        dst.effects_blit(
            (self.x, self.y),
            origin,
            &bitmap,
            &rect,
            opacity,
            &self.effects,
        );
    }

    /// So that no effects are made for what is not on the screen
    fn is_outside(&self, game: &Game) -> bool {
        let effects = &self.effects;
        let is_moved_only = effects.zoom_x == 1.0
            && effects.zoom_y == 1.0
            && effects.angle == 0.0
            && effects.waver_depth == 0;
        let (x, y) = (self.x.wrapping_sub(self.ox), self.y.wrapping_sub(self.oy));
        let screen = Rect::new(0, 0, game.env.screen_width, game.env.screen_height);
        let place = Rect::new(x, y, self.width(), self.height());
        is_moved_only && place.is_out_of_bounds(&screen)
    }

    /// `RefreshBitmap`: the image with tone, flash and turned around, only the part
    /// `sprite_rect`. Without any of these it is the whole image.
    pub fn refresh_bitmap(&mut self, game: &Game) -> Option<Rc<Bitmap>> {
        let bitmap = self.bitmap.clone()?;
        self.sprite_rect
            .adjust_to_size(bitmap.width(), bitmap.height());
        if self.has_prepared_effects() {
            return self.prepare(game, &bitmap);
        }
        self.prepared = None;
        Some(bitmap)
    }

    /// The image with effects is kept as long as nothing of them changes.
    fn prepare(&mut self, game: &Game, bitmap: &Rc<Bitmap>) -> Option<Rc<Bitmap>> {
        let flip = (self.flip_x, self.flip_y);
        let is_valid = |prepared: &Prepared| {
            !self.dirty
                && !self.bitmap_changed
                && prepared.sprite_rect == self.sprite_rect
                && prepared.tone == self.tone
                && prepared.flash == self.flash
                && prepared.flip == flip
        };
        // Gone before the cache is asked, which only knows images that somebody still has
        drop(self.prepared.take_if(|prepared| !is_valid(prepared)));
        if self.prepared.is_none() {
            let (rect, tone, flash) = (self.sprite_rect, self.tone, self.flash);
            let bitmap = cache::sprite_effect(game, bitmap, &rect, flip, tone, flash, self.dirty)?;
            self.dirty = false;
            self.prepared = Some(Prepared {
                bitmap,
                sprite_rect: rect,
                tone,
                flash,
                flip,
            });
        }
        self.prepared
            .as_ref()
            .map(|prepared| prepared.bitmap.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::game;

    /// 32x32 with other colors in each quarter
    fn quarters() -> Rc<Bitmap> {
        let mut bitmap = Bitmap::new(32, 32, true).unwrap();
        for (x, y, color) in [(0, 0, RED), (16, 0, GREEN), (0, 16, BLUE), (16, 16, RED)] {
            bitmap.fill_rect(&Rect::new(x, y, 16, 16), color);
        }
        bitmap.set_id("quarters".into());
        Rc::new(bitmap)
    }

    /// Filling with 255 gives 254, as in the original.
    const RED: Color = Color::new(255, 0, 0, 255);
    const GREEN: Color = Color::new(0, 255, 0, 255);
    const BLUE: Color = Color::new(0, 0, 255, 255);

    fn draw(game: &Game, sprite: &mut Sprite) -> Bitmap {
        let mut dst = Bitmap::with_color(320, 240, Color::new(0, 0, 0, 255)).unwrap();
        sprite.draw(game, &mut dst);
        dst
    }

    fn at(bitmap: &Bitmap, x: i32, y: i32) -> u32 {
        bitmap.pixels()[(y * bitmap.width() + x) as usize] & 0xFF_FFFF
    }

    #[test]
    fn origin_and_offset_of_a_small_map() {
        let mut sprite = Sprite::new(quarters());
        (sprite.x, sprite.y) = (100, 50);
        (sprite.ox, sprite.oy) = (16, 16);
        (sprite.render_ox, sprite.render_oy) = (4, 8);
        let screen = draw(&game(vec![]), &mut sprite);
        assert_eq!(at(&screen, 87, 42), 0);
        assert_eq!(at(&screen, 88, 42), 0xFE0000);
        assert_eq!(at(&screen, 104, 42), 0x00FE00);
        assert_eq!(at(&screen, 88, 58), 0x0000FE);
        assert_eq!(at(&screen, 119, 73), 0xFE0000);
        assert_eq!(at(&screen, 120, 73), 0);
    }

    /// The effects are made for `sprite_rect`, and `src_rect` is found in them.
    #[test]
    fn a_part_that_is_turned_around() {
        let game = game(vec![]);
        let mut sprite = Sprite::new(quarters());
        sprite.sprite_rect = Rect::new(16, 0, 16, 32);
        sprite.src_rect = Rect::new(0, 0, 16, 24);
        assert_eq!(at(&draw(&game, &mut sprite), 0, 0), 0x00FE00);
        sprite.flip_y = true;
        let screen = draw(&game, &mut sprite);
        // Of the 32 rows the last 24 are visible, the green ones at the end
        assert_eq!(at(&screen, 0, 0), 0xFE0000);
        assert_eq!(at(&screen, 0, 7), 0xFE0000);
        assert_eq!(at(&screen, 0, 8), 0x00FE00);
        assert_eq!(at(&screen, 0, 23), 0x00FE00);
        assert_eq!(at(&screen, 0, 24), 0);
    }

    #[test]
    fn the_image_with_effects_is_kept() {
        let game = game(vec![]);
        let mut sprite = Sprite::new(quarters());
        sprite.flash = GREEN;
        assert_eq!(at(&draw(&game, &mut sprite), 0, 20), 0x00FE00);
        let image = |sprite: &Sprite| Rc::as_ptr(&sprite.prepared.as_ref().unwrap().bitmap);
        let first = image(&sprite);
        sprite.x = 5;
        draw(&game, &mut sprite);
        assert_eq!(image(&sprite), first);
        // Two sprites with the same effects have one image
        let mut other = Sprite::new(quarters());
        other.flash = GREEN;
        draw(&game, &mut other);
        assert_eq!(image(&other), first);
        sprite.dirty = true;
        draw(&game, &mut sprite);
        assert_ne!(image(&sprite), first);
        assert!(!sprite.dirty);
        sprite.flash = Color::default();
        draw(&game, &mut sprite);
        assert!(sprite.prepared.is_none());
    }

    #[test]
    fn opacity_and_bush() {
        let game = game(vec![]);
        let mut sprite = Sprite::new(quarters());
        sprite.set_opacity(255);
        sprite.bush_depth = 8;
        let screen = draw(&game, &mut sprite);
        assert_eq!(at(&screen, 0, 23), 0x0000FE);
        assert_eq!(at(&screen, 0, 24), 0x00007F);
        sprite.set_opacity(0);
        assert_eq!(at(&draw(&game, &mut sprite), 0, 0), 0);
    }
}
