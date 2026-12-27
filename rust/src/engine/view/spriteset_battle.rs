//! Everything that a battle shows except windows: `src/spriteset_battle.cpp`, and the sprites
//! that the original keeps in the battlers and in the scene.
//!
//! It lives as long as the battle: from `battle::init` to `battle::quit`. The arrows of the
//! scene of 2003 are in `view.sprites`.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::background::Background;
use super::battle_animation::{self, AnimationSprite};
use super::cache;
use super::list::{Id, Z, priority};
use super::screen::Screen;
use super::sprite::Sprite;
use super::sprite_actor::SpriteActor;
use super::sprite_enemy::SpriteEnemy;
use super::sprite_timer::SpriteTimer;
use super::sprite_weapon::SpriteWeapon;
use crate::engine::battler::{BattlerId, Side};
use crate::engine::env::Env;
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::gfx::bitmap::Bitmap;
use crate::lcf::{self, Animation, System};

pub struct SpritesetBattle {
    pub background: Option<Background>,
    /// The name that `background` was made for
    background_name: String,
    timers: [SpriteTimer; 2],
    screen: Screen,
    /// By ID. Only in battles of 2003
    pub actors: BTreeMap<i32, SpriteActor>,
    pub weapons: BTreeMap<i32, SpriteWeapon>,
    /// By index in `battle.enemies`
    pub enemies: BTreeMap<usize, SpriteEnemy>,
    /// Weapons that fly
    pub ranged_weapons: Vec<SpriteWeapon>,
    /// The pictures of `battle.animations`
    pub animations: [Option<AnimationSprite>; 2],
    /// By number; the oldest has the smallest one.
    pub float_texts: BTreeMap<u32, FloatText>,
}

/// A number or word that jumps at a battler and disappears
pub struct FloatText {
    pub sprite: Sprite,
    pub z: Z,
    /// Frames
    pub remaining_time: i32,
}

/// `Sprite_Battler::FixedFacing`: a setting of the database that keeps the direction of a sprite
pub(super) mod facing {
    use super::{Game, Sprite, System};

    pub const DISABLED: i32 = 0;
    pub const ALWAYS_FLIPPED: i32 = 1;
    pub const NEVER_FLIPPED: i32 = 2;

    /// The value for a new sprite. `direction` is the one of the database.
    pub fn fixed(game: &Game, direction: i32) -> i32 {
        let is_usual_formation = matches!(
            game.battle.condition,
            System::BATTLE_CONDITION_NONE | System::BATTLE_CONDITION_INITIATIVE
        );
        match is_usual_formation && !game.env.has_rpg2k_battle_system() && direction > 0 {
            true => direction,
            false => DISABLED,
        }
    }

    /// `SetFixedFlipX`
    pub fn flip(sprite: &mut Sprite, fixed_facing: i32) {
        match fixed_facing {
            ALWAYS_FLIPPED => sprite.flip_x = true,
            NEVER_FLIPPED => sprite.flip_x = false,
            _ => {}
        }
    }
}

/// The constructor, with the background and the terrain of `game.battle`
pub fn create(game: &mut Game) {
    let background_name = game.battle.background_name.clone();
    let background = match background_name.as_str() {
        "" => Background::from_terrain(game, game.battle.terrain_id),
        name => Background::from_name(game, name),
    };
    let view = SpritesetBattle {
        background: Some(background),
        background_name,
        timers: [SpriteTimer::new(game, 0), SpriteTimer::new(game, 1)],
        screen: Screen::default(),
        actors: BTreeMap::new(),
        weapons: BTreeMap::new(),
        enemies: BTreeMap::new(),
        ranged_weapons: Vec::new(),
        animations: [None, None],
        float_texts: BTreeMap::new(),
    };
    game.view.battle = Some(view);
    for id in [
        Id::BattleBackground,
        Id::BattleTimer(0),
        Id::BattleTimer(1),
        Id::BattleScreen,
    ] {
        game.view.list.add(id);
    }
}

/// In each frame
pub fn update(game: &mut Game) {
    let name = &game.battle.background_name;
    let view = game.view.battle.as_ref();
    if view.is_some_and(|view| view.background_name != *name) {
        let name = name.clone();
        let background = (!name.is_empty()).then(|| Background::from_name(game, &name));
        if background.is_some() {
            game.view.list.add(Id::BattleBackground);
        }
        if let Some(view) = &mut game.view.battle {
            view.background_name = name;
            view.background = background;
        }
    }
    let view = game.view.battle.as_mut();
    // Without one the original crashes
    if let Some(background) = view.and_then(|view| view.background.as_mut()) {
        background.tone = game.screen.tone();
        background.update();
    }
}

/// `ResetZ` of the sprite, after the battler has moved
pub fn reset_z(game: &mut Game, battler: BattlerId) {
    let Some(view) = &mut game.view.battle else {
        return;
    };
    match battler {
        BattlerId::Actor(id) => {
            let Some(actor) = view.actors.get_mut(&id) else {
                return;
            };
            let Some(data) = game.actors.get(id) else {
                return;
            };
            const HALF_HEIGHT: i32 = 24;
            let y = data.battle.position.1.wrapping_add(HALF_HEIGHT);
            actor.z = battler_z(Side::Allies, y, id);
            if let Some(pose) = &mut actor.animation {
                pose.z = actor.z;
            }
        }
        BattlerId::Enemy(index) => {
            let Some(sprite) = view.enemies.get_mut(&index) else {
                return;
            };
            let enemy = &game.battle.enemies[index];
            let height = sprite.sprite.bitmap().map_or(0, |image| image.height());
            let y = enemy.battle.position.1.wrapping_add(height / 2);
            sprite.z = battler_z(Side::Enemies, y, enemy.member.id);
        }
    }
}

/// `Sprite_Battler::ResetZ`: who stands lower on the screen is in front, `y` is the lower end.
/// Enemies are in front of actors in the same row, and small IDs in front of large ones.
fn battler_z(side: Side, y: i32, id: i32) -> Z {
    const ID_LIMIT: i32 = 128;
    // Sic: negative numbers go through 64 bits
    let row = (side as Z).wrapping_add(y as Z);
    (row.wrapping_mul(ID_LIMIT as Z))
        .wrapping_add(ID_LIMIT.wrapping_sub(id) as Z)
        .wrapping_add(priority::BATTLER)
}

/// Where a battler is on the screen, also while it shakes or hovers
pub(super) fn display_position(game: &Game, battler: BattlerId) -> (i32, i32) {
    game.battler(battler)
        .display_position(&game.env, &game.screen)
}

/// Where an animation for the whole screen is in a battle
pub(super) fn screen_animation_place(env: &Env) -> (i32, i32) {
    let (x, y) = env.menu_offset;
    (x + env.screen_width / 2, y + env.screen_height / 3)
}

/// Width and height of the battler's sprite, `None` without one
pub fn sprite_size(game: &Game, battler: BattlerId) -> Option<(i32, i32)> {
    let view = game.view.battle.as_ref()?;
    match battler {
        BattlerId::Actor(id) => view.actors.get(&id).map(|sprite| sprite.size(game)),
        BattlerId::Enemy(index) => view.enemies.get(&index).map(|sprite| sprite.size(game)),
    }
}

/// `z` of the battler's sprite, `None` without one
pub fn sprite_z(game: &Game, battler: BattlerId) -> Option<Z> {
    game.view.battle.as_ref()?.battler_z(battler)
}

/// A new text above a battler: the end of `DrawFloatText`. `(x, y)` is the place in the battle.
pub fn add_float_text(game: &mut Game, (x, y): (i32, i32), color: i32, text: &str) {
    /// Of `FloatText`
    const FRAMES: i32 = 30;
    let font = Font::current(&game.env, &game.system.data);
    let text = &text_draw::resolve_symbols(game, text);
    let rect = text_draw::size(&font, text);
    let Some(mut image) = Bitmap::new(rect.width, rect.height, true) else {
        return;
    };
    let system = cache::system_or_black(game, false);
    let at = (-rect.x, -rect.y);
    text_draw::draw(&mut image, at, &font, (&system, color), text, Align::Left);

    let mut sprite = Sprite::new(Rc::new(image));
    let offset = game.env.menu_offset;
    (sprite.ox, sprite.oy) = (rect.width / 2, rect.height + 5);
    sprite.x = offset.0.wrapping_add(x);
    // It jumps, and the place is the highest point
    sprite.y = offset.1.wrapping_add(y).wrapping_add(5);
    let float_text = FloatText {
        sprite,
        z: priority::WINDOW.wrapping_add(y as Z),
        remaining_time: FRAMES,
    };
    if let Some(view) = &mut game.view.battle {
        let last = view.float_texts.last_key_value();
        let number = last.map_or(0, |(number, _)| number + 1);
        view.float_texts.insert(number, float_text);
        game.view.list.add(Id::FloatText(number));
    }
}

/// The loop of `Scene_Battle_Rpg2k3::UpdateAnimations` for the texts
pub fn update_float_texts(game: &mut Game) {
    let Some(view) = &mut game.view.battle else {
        return;
    };
    view.float_texts.retain(|_, text| {
        let time = &mut text.remaining_time;
        if *time % 2 == 0 {
            let step = match *time {
                ..=10 => 1,
                11..20 => 0,
                _ => -1,
            };
            text.sprite.y = text.sprite.y.wrapping_add(step);
        }
        *time -= 1;
        *time > 0
    });
}

impl SpritesetBattle {
    fn battler_z(&self, battler: BattlerId) -> Option<Z> {
        match battler {
            BattlerId::Actor(id) => self.actors.get(&id).map(|sprite| sprite.z),
            BattlerId::Enemy(index) => self.enemies.get(&index).map(|sprite| sprite.z),
        }
    }

    /// The `z` of something and whether it is visible, `None` if it does not exist (any more)
    pub fn place(&self, id: Id) -> Option<(Z, bool)> {
        Some(match id {
            Id::BattleBackground => {
                (self.background.as_ref()).map(|_| (priority::BACKGROUND, true))?
            }
            Id::BattleTimer(_) => (priority::TIMER, true),
            Id::BattleScreen => (priority::SCREEN, true),
            Id::Battler(battler) => (self.battler_z(battler)?, true),
            Id::PoseAnimation(actor_id) => {
                let pose = self.actors.get(&actor_id)?.animation.as_ref()?;
                (pose.z, pose.cells.sprite.visible)
            }
            Id::Weapon(actor_id) => (self.weapons.get(&actor_id)?.z, true),
            Id::RangedWeapon(index) => (self.ranged_weapons.get(index)?.z, true),
            Id::TargetAnimation(side) => {
                let animation = self.animations[side as usize].as_ref();
                animation.map(|_| (priority::BATTLE_ANIMATION, true))?
            }
            Id::FloatText(number) => (self.float_texts.get(&number)?.z, true),
            _ => return None,
        })
    }

    pub fn draw(&mut self, game: &Game, id: Id, dst: &mut Bitmap) {
        match id {
            Id::BattleBackground => {
                if let Some(background) = &self.background {
                    background.draw(game, dst);
                }
            }
            Id::BattleTimer(which) => self.timers[which].draw(game, dst),
            Id::BattleScreen => self.screen.draw(game, dst),
            Id::Battler(BattlerId::Actor(id)) => {
                if let Some(sprite) = self.actors.get_mut(&id) {
                    sprite.draw(game, dst);
                }
            }
            Id::Battler(BattlerId::Enemy(index)) => {
                if let Some(sprite) = self.enemies.get_mut(&index) {
                    sprite.draw(game, dst);
                }
            }
            Id::PoseAnimation(id) => {
                if let Some(sprite) = self.actors.get_mut(&id) {
                    sprite.draw_animation(game, dst);
                }
            }
            Id::Weapon(id) => {
                if let Some(weapon) = self.weapons.get_mut(&id) {
                    weapon.draw(game, dst);
                }
            }
            Id::RangedWeapon(index) => {
                if let Some(weapon) = self.ranged_weapons.get_mut(index) {
                    weapon.draw(game, dst);
                }
            }
            Id::TargetAnimation(side) => self.draw_animation(game, side, dst),
            Id::FloatText(number) => {
                if let Some(text) = self.float_texts.get_mut(&number) {
                    text.sprite.draw(game, dst);
                }
            }
            _ => {}
        }
    }

    /// `BattleAnimationBattle::Draw`
    fn draw_animation(&mut self, game: &Game, side: Side, dst: &mut Bitmap) {
        let index = side as usize;
        let animation = game.battle.animations[index].as_ref();
        let Some(animation) = animation.filter(|a| !a.only_sound && !a.is_done()) else {
            return;
        };
        let Some(data) = lcf::element(&game.env.db.animations, animation.animation_id) else {
            return;
        };
        // The sprites of the targets are asked for their sizes meanwhile
        let Some(mut cells) = self.animations[index].take() else {
            return;
        };
        cells.sprite.flash = animation.flash;
        let frame = animation.real_frame();
        if data.scope == Animation::SCOPE_SCREEN {
            let place = screen_animation_place(&game.env);
            cells.draw_at(game, data, frame, place, dst);
        } else {
            let (menu_x, menu_y) = game.env.menu_offset;
            for &battler in animation.battlers() {
                let height = self.height_for_animation(game, battler, data);
                let offset = battle_animation::target_offset(data, height);
                // Sic: not where it is drawn, which is different while it shakes or hovers
                let (x, y) = game.battler_data(battler).position;
                let place = (
                    x.wrapping_add(menu_x),
                    y.wrapping_add(menu_y).wrapping_add(offset),
                );
                cells.draw_at(game, data, frame, place, dst);
            }
        }
        self.animations[index] = Some(cells);
    }

    /// The height of a target, 0 without a sprite
    fn height_for_animation(&self, game: &Game, battler: BattlerId, data: &Animation) -> i32 {
        match battler {
            BattlerId::Enemy(index) => {
                let enemy = self.enemies.get(&index);
                enemy.map_or(0, |enemy| enemy.size(game).1)
            }
            BattlerId::Actor(id) => match self.actors.get(&id) {
                Some(actor) if actor.sprite.bitmap().is_some() => actor.size(game).1,
                // Sic: the size of the animation, also if the pose of the actor has another one
                Some(_) => battle_animation::cell_size(data) / 2,
                None => 0,
            },
        }
    }
}
