//! The shadow of the airship: `src/sprite_airshipshadow.cpp`.

use std::rc::Rc;

use super::cache;
use super::list::{Z, priority};
use super::sprite::Sprite;
use super::sprite_character::screen_z;
use crate::engine::character;
use crate::engine::game::{CharId, Game};
use crate::engine::map::TILE_SIZE;
use crate::engine::vehicle::VehicleType;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

pub struct SpriteAirshipShadow {
    pub sprite: Sprite,
    pub z: Z,
    /// As in `SpriteCharacter`
    pub offset: (i32, i32),
}

impl SpriteAirshipShadow {
    pub fn new(game: &Game, offset: (i32, i32)) -> Self {
        let mut bitmap = Bitmap::new(TILE_SIZE, TILE_SIZE, true).expect("the size is valid");
        // Sic: always the same name, so an image with the tone of the screen that another copy
        // still has is found again when the system graphic has changed
        bitmap.set_id("AirshipShadow".into());
        let mut shadow = Self {
            sprite: Sprite::new(Rc::new(bitmap)),
            z: priority::PLAYER,
            offset,
        };
        (shadow.sprite.ox, shadow.sprite.oy) = (TILE_SIZE / 2, TILE_SIZE);
        shadow.recreate(game);
        shadow
    }

    /// `RecreateShadow`: it is a part of the system graphic, two pictures over each other. Sic:
    /// the image with the tone of the screen stays until that changes.
    pub fn recreate(&mut self, game: &Game) {
        let Some(bitmap) = self.sprite.bitmap_mut() else {
            return;
        };
        bitmap.clear();
        if let Some(system) = cache::system(game, false) {
            // 26 percent
            let opacity = Opacity::new(66);
            for x in [128, 144] {
                bitmap.blit(0, 0, &system, &Rect::new(x, 32, 16, 16), opacity);
            }
        }
    }

    pub fn update(&mut self, game: &Game) {
        self.sprite.visible = game.player.in_airship();
        if self.sprite.visible {
            let airship = CharId::Vehicle(VehicleType::Airship);
            self.z = screen_z(game, airship, self.offset).wrapping_sub(1);
        }
    }

    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let altitude = game.vehicle(VehicleType::Airship).altitude();
        let opacity = f64::from(altitude) / f64::from(TILE_SIZE) * 255.0;
        self.sprite.set_opacity(opacity as i32);

        let player = CharId::Player;
        let (x, y) = self.offset;
        self.sprite.x = character::screen_x(game, player).wrapping_add(x);
        // On the ground, also while the player jumps
        let jump_height = game.character(player).jump_height();
        let ground = character::screen_y(game, player, true).wrapping_add(jump_height);
        self.sprite.y = ground.wrapping_add(y);
        self.sprite.draw(game, dst);
    }
}
