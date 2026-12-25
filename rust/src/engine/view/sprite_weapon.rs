//! The weapon of an actor in a battle of 2003: `src/sprite_weapon.cpp`.

use super::cache;
use super::list::{Id, Z};
use super::sprite::Sprite;
use super::spriteset_battle;
use crate::engine::battler::BattlerId;
use crate::engine::game::Game;
use crate::engine::output;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;
use crate::lcf;

/// Width and height of a weapon in the image
const SIZE: i32 = 64;

pub struct SpriteWeapon {
    pub actor_id: i32,
    /// The scene moves one that flies.
    pub sprite: Sprite,
    pub z: Z,
    weapon_animation_id: i32,
    ranged: bool,
    attacking: bool,
    cycle: i32,
    /// Always -1: the original never sets it.
    sprite_frame: i32,
}

/// The weapon that an actor holds. One that is there already is replaced.
pub fn add(game: &mut Game, actor_id: i32) {
    let weapon = SpriteWeapon::new(game, actor_id);
    if let Some(view) = &mut game.view.battle {
        view.weapons.insert(actor_id, weapon);
        game.view.list.add(Id::Weapon(actor_id));
    }
}

impl SpriteWeapon {
    /// Not on the list yet
    pub fn new(game: &Game, actor_id: i32) -> Self {
        let at = spriteset_battle::display_position(game, BattlerId::Actor(actor_id));
        let mut sprite = Sprite::default();
        (sprite.x, sprite.y) = at;
        (sprite.ox, sprite.oy) = (SIZE / 2, SIZE / 2);
        Self {
            actor_id,
            sprite,
            z: 0,
            weapon_animation_id: 0,
            ranged: false,
            attacking: false,
            cycle: 0,
            sprite_frame: -1,
        }
    }

    pub fn update(&mut self, game: &Game) {
        self.cycle += 1;
        let actor = game.battler(BattlerId::Actor(self.actor_id));
        let is_flipped = actor.is_direction_flipped();
        let frame = (self.cycle / 10).min(2);
        let frame = if is_flipped { 2 - frame } else { frame };
        if frame == self.sprite_frame {
            return;
        }
        let animation_id = actor.battle_animation_id(&game.env);
        let Some(animation) = lcf::element(&game.env.db.battleranimations, animation_id) else {
            // Sic: it asks again, and each question has a warning of its own
            let animation_id = actor.battle_animation_id(&game.env);
            output::warning(format_args!("Invalid battler animation ID {animation_id}"));
            return;
        };
        if let Some(weapon) = lcf::element(&animation.weapons, self.weapon_animation_id) {
            self.sprite.src_rect = weapon_rect(frame, weapon.weapon_index);
            self.sprite.flip_x = is_flipped;
        }
    }

    pub fn set_weapon_animation(&mut self, weapon_animation_id: i32) {
        self.weapon_animation_id = weapon_animation_id;
    }

    pub fn set_ranged(&mut self, ranged: bool) {
        self.ranged = ranged;
    }

    /// `StartAttack`
    pub fn start_attack(&mut self, game: &Game, secondary_weapon: bool) {
        let id = BattlerId::Actor(self.actor_id);
        let actor = game.battler(id);
        let is_flipped = actor.is_direction_flipped();
        let z = spriteset_battle::sprite_z(game, id).unwrap_or(0);
        // One hand is in front of the actor, the other one behind
        self.z = match secondary_weapon != is_flipped {
            true => z.wrapping_add(1),
            false => z.wrapping_sub(1),
        };
        self.cycle = 0;
        self.attacking = true;

        let animation_id = actor.battle_animation_id(&game.env);
        if animation_id <= 0 {
            return;
        }
        let Some(animation) = lcf::element(&game.env.db.battleranimations, animation_id) else {
            output::warning(format_args!("Invalid battler animation ID {animation_id}"));
            return;
        };
        let Some(weapon) = lcf::element(&animation.weapons, self.weapon_animation_id) else {
            output::warning(format_args!(
                "Invalid weapon animation ID {}",
                self.weapon_animation_id
            ));
            return;
        };
        // A program that ends loads nothing any more
        if !weapon.weapon_name.is_empty() && !game.exit_flag {
            let image = cache::battle_weapon(game, &weapon.weapon_name);
            self.sprite.set_bitmap(Some(image));
            self.sprite.flip_x = is_flipped;
            self.sprite.src_rect = weapon_rect(0, weapon.weapon_index);
        }
    }

    pub fn stop_attack(&mut self) {
        self.attacking = false;
    }

    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        if !self.attacking {
            return;
        }
        let actor = BattlerId::Actor(self.actor_id);
        let sprite = &mut self.sprite;
        sprite.tone = game.screen.tone();
        if !self.ranged {
            (sprite.x, sprite.y) = spriteset_battle::display_position(game, actor);
        }
        sprite.flash = game.battler_data(actor).flash_color();
        sprite.draw(game, dst);
    }
}

fn weapon_rect(frame: i32, index: i32) -> Rect {
    Rect::new(frame * SIZE, index.wrapping_mul(SIZE), SIZE, SIZE)
}
