//! An enemy in a battle: `src/sprite_enemy.cpp`.

use std::rc::Rc;

use super::cache;
use super::list::{Id, Z};
use super::sprite::Sprite;
use super::spriteset_battle::{self, facing};
use crate::engine::battler::{self, BattlerId};
use crate::engine::enemy::EXPLODE_FRAMES;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;

pub struct SpriteEnemy {
    /// In `battle.enemies`
    pub index: usize,
    pub sprite: Sprite,
    pub z: Z,
    /// Name and hue of the picture
    name: String,
    hue: i32,
    /// One of [`facing`]
    fixed_facing: i32,
}

/// The constructor. One that is there already is replaced.
pub fn add(game: &mut Game, index: usize) {
    let commands = &game.env.db.battlecommands;
    let direction = commands.easyrpg_fixed_enemy_facing_direction;
    let enemy = SpriteEnemy {
        index,
        sprite: Sprite::default(),
        z: 0,
        name: String::new(),
        hue: 0,
        fixed_facing: facing::fixed(game, direction),
    };
    let Some(view) = &mut game.view.battle else {
        return;
    };
    view.enemies.insert(index, enemy);
    game.view.list.add(Id::Battler(BattlerId::Enemy(index)));
    create_sprite(game, index);
}

/// `Refresh`: the enemy has become another one.
pub fn refresh(game: &mut Game, index: usize) {
    let data = game.battle.enemies[index].db(&game.env);
    let view = game.view.battle.as_ref();
    let Some(sprite) = view.and_then(|view| view.enemies.get(&index)) else {
        return;
    };
    if sprite.name != data.battler_name || sprite.hue != data.battler_hue {
        create_sprite(game, index);
    }
}

/// `CreateSprite`
fn create_sprite(game: &mut Game, index: usize) {
    let enemy = BattlerId::Enemy(index);
    let place = spriteset_battle::display_position(game, enemy);
    let data = game.battle.enemies[index].db(&game.env);
    let (name, hue) = (data.battler_name.clone(), data.battler_hue);
    let image = if name.is_empty() {
        Bitmap::new(0, 0, true).map(Rc::new)
    } else if game.exit_flag {
        // A program that ends loads nothing any more
        None
    } else {
        Some(picture(game, &name, hue))
    };

    let view = game.view.battle.as_mut();
    let Some(view) = view.and_then(|view| view.enemies.get_mut(&index)) else {
        return;
    };
    (view.name, view.hue) = (name, hue);
    let sprite = &mut view.sprite;
    (sprite.x, sprite.y) = place;
    if let Some(image) = image {
        (sprite.ox, sprite.oy) = (image.width() / 2, image.height() / 2);
        sprite.set_bitmap(Some(image));
        spriteset_battle::reset_z(game, enemy);
    }
}

/// `OnMonsterSpriteReady`: the image with other colors
fn picture(game: &Game, name: &str, hue: i32) -> Rc<Bitmap> {
    let image = cache::monster(game, name);
    if hue == 0 {
        return image;
    }
    let Some(mut changed) = Bitmap::new(image.width(), image.height(), true) else {
        return image;
    };
    changed.hue_change_blit(0, 0, &image, &image.rect(), f64::from(hue));
    changed.set_id(format!("{},hue={hue}", image.id()));
    Rc::new(changed)
}

impl SpriteEnemy {
    /// `GetWidth` and `GetHeight`
    pub fn size(&self, _game: &Game) -> (i32, i32) {
        (self.sprite.width(), self.sprite.height())
    }

    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let id = BattlerId::Enemy(self.index);
        let enemy = &game.battle.enemies[self.index];
        let (death, explode) = (enemy.death_timer, enemy.explode_timer);
        let is_gone = death == 0 && explode == 0 && !battler::exists(game, id);
        if is_gone || enemy.blink_timer % 10 >= 5 {
            return;
        }

        let (mut opacity, mut zoom) = (255, 1.0);
        if death > 0 {
            opacity = 7 * death;
        } else if explode > 0 {
            opacity = 12 * explode;
            zoom += f64::from(EXPLODE_FRAMES - explode) / f64::from(EXPLODE_FRAMES);
        }
        if enemy.db(&game.env).transparent {
            opacity = 160 * opacity / 255;
        }

        let sprite = &mut self.sprite;
        sprite.set_opacity(opacity);
        (sprite.effects.zoom_x, sprite.effects.zoom_y) = (zoom, zoom);
        sprite.tone = game.screen.tone();
        (sprite.x, sprite.y) = spriteset_battle::display_position(game, id);
        sprite.flash = enemy.battle.flash_color();
        match self.fixed_facing {
            facing::DISABLED => sprite.flip_x = enemy.battle.direction_flipped,
            fixed_facing => facing::flip(sprite, fixed_facing),
        }
        sprite.draw(game, dst);
    }
}
