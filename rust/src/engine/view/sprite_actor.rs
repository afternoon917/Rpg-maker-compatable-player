//! An actor in a battle of RPG Maker 2003: `src/sprite_actor.cpp` and `sprite_battler.cpp`.
//!
//! The functions with `&mut Game` do nothing for an actor without a sprite.

use super::battle_animation::{self, AnimationSprite};
use super::cache;
use super::list::{Id, Z};
use super::sprite::Sprite;
use super::spriteset_battle::{self, facing};
use crate::engine::battle_animation::BattleAnimation;
use crate::engine::battler::BattlerId;
use crate::engine::game::Game;
use crate::engine::output;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;
use crate::lcf::{self, Animation, BattlerAnimationPose, Database, State};

/// Width and height of a figure in the image
const SIZE: i32 = 48;

pub struct SpriteActor {
    pub actor_id: i32,
    pub sprite: Sprite,
    pub z: Z,
    /// Number of the pose, one of [`state`]
    anim_state: i32,
    cycle: i32,
    /// Always -1: the original never sets it.
    sprite_frame: i32,
    loop_state: LoopState,
    old_hidden: bool,
    /// The pose is a battle animation instead of a picture.
    pub animation: Option<PoseAnimation>,
    /// False while a new pose has not been shown once
    idling: bool,
    do_not_draw: bool,
    normal_attacking: bool,
    /// Where the actor is, and before that its places in the last frames, which are drawn too.
    /// Never empty
    images: Vec<(i32, i32)>,
    /// -1 or the frames since the end of the afterimages
    afterimage_fade: i32,
    /// One of [`facing`]
    fixed_facing: i32,
}

/// A battle animation as a pose: `BattleAnimationBattler`
pub struct PoseAnimation {
    pub animation: BattleAnimation,
    pub cells: AnimationSprite,
    pub z: Z,
}

/// `AnimationState_...`: the poses, numbers of `BattlerAnimation::poses`
pub mod state {
    pub const IDLE: i32 = 1;
    pub const RIGHT_HAND: i32 = 2;
    pub const LEFT_HAND: i32 = 3;
    pub const SKILL_USE: i32 = 4;
    pub const DEAD: i32 = 5;
    pub const DAMAGE: i32 = 6;
    pub const BAD_STATUS: i32 = 7;
    pub const DEFENDING: i32 = 8;
    pub const WALKING_LEFT: i32 = 9;
    pub const WALKING_RIGHT: i32 = 10;
    pub const VICTORY: i32 = 11;
    pub const ITEM: i32 = 12;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopState {
    /// `DefaultAnimationAfterFinish`
    #[default]
    DefaultAfterFinish,
    Loop,
    WaitAfterFinish,
}

/// The constructor. One that is there already is replaced.
pub fn add(game: &mut Game, actor_id: i32) {
    let at = spriteset_battle::display_position(game, BattlerId::Actor(actor_id));
    let mut sprite = Sprite::default();
    (sprite.x, sprite.y) = at;
    (sprite.ox, sprite.oy) = (SIZE / 2, SIZE / 2);
    let actor = SpriteActor {
        actor_id,
        sprite,
        z: 0,
        anim_state: state::IDLE,
        cycle: 0,
        sprite_frame: -1,
        loop_state: LoopState::default(),
        old_hidden: false,
        animation: None,
        idling: false,
        do_not_draw: false,
        normal_attacking: false,
        images: vec![at],
        afterimage_fade: -1,
        fixed_facing: facing::DISABLED,
    };
    let Some(view) = &mut game.view.battle else {
        return;
    };
    view.actors.insert(actor_id, actor);
    let battler = BattlerId::Actor(actor_id);
    game.view.list.add(Id::Battler(battler));
    spriteset_battle::reset_z(game, battler);
    set_animation_state(game, actor_id, state::IDLE, LoopState::Loop, 0);
    let commands = &game.env.db.battlecommands;
    let direction = commands.easyrpg_fixed_actor_facing_direction;
    let fixed_facing = facing::fixed(game, direction);
    if let Some(sprite) = sprite_mut(game, actor_id) {
        sprite.idling = true;
        sprite.fixed_facing = fixed_facing;
    }
}

pub fn update(game: &mut Game, actor_id: i32) {
    let Some(actor) = sprite(game, actor_id) else {
        return;
    };
    let was_hidden = actor.old_hidden;
    let is_hidden = game.battler(BattlerId::Actor(actor_id)).is_hidden();
    if was_hidden && !is_hidden {
        do_idle_animation(game, actor_id);
    }
    let Some(actor) = sprite_mut(game, actor_id) else {
        return;
    };
    actor.old_hidden = is_hidden;
    actor.cycle += 1;
    if actor.anim_state > 0 && game.env.is_rpg2k3() {
        update_position(game, actor_id);
        if let Some(pose) = sprite_mut(game, actor_id).and_then(|actor| actor.animation.take()) {
            return update_pose_animation(game, actor_id, pose);
        }
        if !update_figure(game, actor_id) {
            return;
        }
    }
    let is_flipped = game
        .battler_data(BattlerId::Actor(actor_id))
        .direction_flipped;
    if let Some(SpriteActor {
        sprite, animation, ..
    }) = sprite_mut(game, actor_id)
    {
        if let Some(pose) = animation {
            pose.cells.sprite.visible = sprite.visible;
        }
        sprite.flip_x = is_flipped;
    }
}

/// The part of `Update` for a pose that is a battle animation
fn update_pose_animation(game: &mut Game, actor_id: i32, mut pose: PoseAnimation) {
    let Some(actor) = sprite(game, actor_id) else {
        return;
    };
    let loop_state = actor.loop_state;
    // `IsSpriteDirectionFlipped`
    pose.cells.invert = match actor.fixed_facing {
        facing::ALWAYS_FLIPPED => true,
        facing::NEVER_FLIPPED => false,
        _ => {
            game.battler_data(BattlerId::Actor(actor_id))
                .direction_flipped
        }
    };
    let animation = &mut pose.animation;
    animation.update(game);
    let is_done = animation.is_done();
    if is_done && let Some(data) = data_of(game, animation) {
        match loop_state {
            LoopState::Loop => animation.set_frame(data, 0),
            LoopState::WaitAfterFinish if animation.num_frames > 0 => {
                animation.set_frame(data, animation.num_frames - 1);
            }
            _ => {}
        }
    }
    if let Some(actor) = sprite_mut(game, actor_id) {
        actor.animation = Some(pose);
        if is_done && loop_state == LoopState::WaitAfterFinish {
            actor.idling = true;
        }
    }
    if is_done && loop_state == LoopState::DefaultAfterFinish {
        do_idle_animation(game, actor_id);
    }
}

fn data_of<'a>(game: &'a Game, animation: &BattleAnimation) -> Option<&'a Animation> {
    lcf::element(&game.env.db.animations, animation.animation_id)
}

/// The part of `Update` for a pose that is a picture. False if the function ends here.
fn update_figure(game: &mut Game, actor_id: i32) -> bool {
    let battler = game.battler(BattlerId::Actor(actor_id));
    let mut animation_id = battler.battle_animation_id(&game.env);
    if lcf::element(&game.env.db.battleranimations, animation_id).is_none() {
        // Sic: it asks again for the warning of `pose_of`, and each question has its own one
        animation_id = battler.battle_animation_id(&game.env);
    }
    let (is_defending, is_flipped) = (battler.data().defending, battler.is_direction_flipped());
    let db = game.env.db.clone();
    let Some(actor) = sprite_mut(game, actor_id) else {
        return false;
    };
    let step = actor.cycle / 10;
    let frame = match step {
        _ if is_defending => 0,
        _ if actor.normal_attacking => step.min(2),
        1 | 3 => 1,
        2 => 2,
        // The original reads behind its list from 50 on.
        _ => 0,
    };
    let frame = if is_flipped { 2 - frame } else { frame };
    if frame == actor.sprite_frame {
        return false;
    }
    let anim_state = actor.anim_state;
    let Some(pose) = pose_of(&db, animation_id, anim_state) else {
        return false;
    };
    actor.sprite.src_rect = figure_rect(frame, pose.battler_index);

    let is_slow = actor.idling
        || actor.normal_attacking
        || matches!(
            anim_state,
            state::WALKING_LEFT | state::WALKING_RIGHT | state::VICTORY
        );
    if actor.cycle == if is_slow { 40 } else { 30 } {
        match actor.loop_state {
            LoopState::DefaultAfterFinish => do_idle_animation(game, actor_id),
            LoopState::WaitAfterFinish => {
                // The next frame comes to the end again
                actor.cycle -= 1;
                actor.idling = true;
            }
            LoopState::Loop => actor.cycle = 0,
        }
    }
    true
}

fn figure_rect(frame: i32, index: i32) -> Rect {
    Rect::new(frame * SIZE, index.wrapping_mul(SIZE), SIZE, SIZE)
}

/// A pose of the database. `None` with a warning
fn pose_of(db: &Database, animation_id: i32, anim_state: i32) -> Option<&BattlerAnimationPose> {
    let Some(animation) = lcf::element(&db.battleranimations, animation_id) else {
        output::warning(format_args!("Invalid battler animation ID {animation_id}"));
        return None;
    };
    let pose = lcf::element(&animation.poses, anim_state);
    if pose.is_none() {
        output::warning(format_args!(
            "Animation {}: Invalid battler anim-extension state {anim_state}",
            animation.id
        ));
    }
    pose
}

/// `SetAnimationState`. `animation_id` 0 takes the battle animation of the pose.
pub fn set_animation_state(
    game: &mut Game,
    actor_id: i32,
    state: i32,
    loop_state: LoopState,
    animation_id: i32,
) {
    let Some(actor) = sprite_mut(game, actor_id) else {
        return;
    };
    actor.anim_state = state;
    actor.loop_state = loop_state;
    actor.cycle = 0;
    actor.idling = false;

    let battler = game.battler(BattlerId::Actor(actor_id));
    let battler_animation_id = battler.battle_animation_id(&game.env);
    let is_flipped = battler.is_direction_flipped();
    if battler_animation_id <= 0 {
        return;
    }
    let db = game.env.db.clone();
    let Some(pose) = pose_of(&db, battler_animation_id, state) else {
        return;
    };
    // The old image is gone before another one is loaded: the cache then forgets it if it is old
    if pose.animation_type == BattlerAnimationPose::ANIM_TYPE_BATTLE {
        if let Some(actor) = sprite_mut(game, actor_id) {
            actor.do_not_draw = false;
            actor.sprite.set_bitmap(None);
        }
        let animation_id = match animation_id {
            0 => pose.battle_animation_id,
            animation_id => animation_id,
        };
        let data = lcf::element(&db.animations, animation_id);
        if data.is_none() {
            // The original crashes after this
            output::warning(format_args!("Invalid battle animation ID {animation_id}"));
        }
        let animation = data.map(|data| {
            let mut cells = AnimationSprite::new(game, data);
            cells.invert = is_flipped;
            game.view.list.add(Id::PoseAnimation(actor_id));
            PoseAnimation {
                animation: BattleAnimation::for_pose(animation_id, data, actor_id),
                cells,
                z: 0,
            }
        });
        if let Some(actor) = sprite_mut(game, actor_id) {
            actor.animation = animation.map(|pose| PoseAnimation { z: actor.z, ..pose });
        }
        return;
    }
    let has_name = !pose.battler_name.is_empty();
    if let Some(actor) = sprite_mut(game, actor_id) {
        actor.do_not_draw = !has_name;
        actor.animation = None;
    }
    // A program that ends loads nothing any more
    if has_name && !game.exit_flag {
        let image = cache::battle_charset(game, &pose.battler_name);
        if let Some(actor) = sprite_mut(game, actor_id) {
            actor.sprite.set_bitmap(Some(image));
            actor.sprite.src_rect = figure_rect(0, pose.battler_index);
        }
    }
}

/// `DetectStateChange`: another pose if the actor only stands there.
pub fn detect_state_change(game: &mut Game, actor_id: i32) {
    if is_idling(game, actor_id) {
        do_idle_animation(game, actor_id);
    }
}

/// `IsIdling`. True without a sprite.
pub fn is_idling(game: &Game, actor_id: i32) -> bool {
    sprite(game, actor_id).is_none_or(|sprite| sprite.idling)
}

/// `DoIdleAnimation`: the pose for the state of the actor
pub fn do_idle_animation(game: &mut Game, actor_id: i32) {
    let Some(actor) = sprite(game, actor_id) else {
        return;
    };
    let (anim_state, old_loop_state) = (actor.anim_state, actor.loop_state);
    let battler = game.battler(BattlerId::Actor(actor_id));
    if battler.data().defending {
        set_animation_state(game, actor_id, state::DEFENDING, LoopState::Loop, 0);
    } else {
        let condition = battler.significant_state(&game.env);
        let new_state = match condition {
            // A monster, which only has another picture for its death
            _ if battler.battle_animation_id(&game.env) <= 0 => {
                match condition.is_some_and(|condition| condition.id == State::DEATH_ID) {
                    true => state::DEAD,
                    false => state::IDLE,
                }
            }
            Some(condition) => condition.battler_animation_id.wrapping_add(1),
            None => state::IDLE,
        };
        if new_state != anim_state || old_loop_state == LoopState::DefaultAfterFinish {
            let loop_state = match new_state {
                state::DEAD => LoopState::WaitAfterFinish,
                _ => LoopState::Loop,
            };
            set_animation_state(game, actor_id, new_state, loop_state, 0);
        }
    }
    if let Some(actor) = sprite_mut(game, actor_id) {
        actor.idling = true;
    }
}

/// `UpdatePosition`: also the afterimages
pub fn update_position(game: &mut Game, actor_id: i32) {
    if sprite(game, actor_id).is_none() {
        return;
    }
    let at = spriteset_battle::display_position(game, BattlerId::Actor(actor_id));
    if let Some(actor) = sprite_mut(game, actor_id) {
        actor.move_to(at);
    }
}

pub fn sprite(game: &Game, actor_id: i32) -> Option<&SpriteActor> {
    game.view.battle.as_ref()?.actors.get(&actor_id)
}

pub fn sprite_mut(game: &mut Game, actor_id: i32) -> Option<&mut SpriteActor> {
    game.view.battle.as_mut()?.actors.get_mut(&actor_id)
}

impl SpriteActor {
    /// `GetWidth` and `GetHeight`
    pub fn size(&self, game: &Game) -> (i32, i32) {
        let Some(pose) = &self.animation else {
            return (self.sprite.width(), self.sprite.height());
        };
        // The animation was made of this entry
        let size = data_of(game, &pose.animation).map_or(0, battle_animation::cell_size);
        (size / 2, size / 2)
    }

    /// The end of `UpdatePosition`
    fn move_to(&mut self, at: (i32, i32)) {
        self.images.rotate_right(1);
        self.images[0] = at;
        if self.afterimage_fade >= 0 {
            self.afterimage_fade += 1;
            if self.afterimage_fade as usize >= self.images.len() {
                self.images.truncate(1);
                self.afterimage_fade = -1;
            }
        }
    }

    pub fn set_normal_attacking(&mut self, normal_attacking: bool) {
        self.normal_attacking = normal_attacking;
    }

    /// `SetAnimationLoop`: what comes after the pose
    pub fn set_animation_loop(&mut self, loop_state: LoopState) {
        self.loop_state = loop_state;
    }

    /// `SetAfterimageAmount`
    pub fn set_afterimage_amount(&mut self, amount: usize) {
        self.images.truncate(1);
        self.images.resize(1 + amount, self.images[0]);
    }

    /// `DoAfterimageFade`
    pub fn do_afterimage_fade(&mut self) {
        if self.images.len() > 1 {
            self.afterimage_fade = 0;
        }
    }

    /// `ResetFixedFacingDirection`
    pub fn reset_fixed_facing_direction(&mut self) {
        self.fixed_facing = 0;
    }

    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let battler = game.battler_data(BattlerId::Actor(self.actor_id));
        // Issue 1708 of the original: a pose without a picture shows nothing
        if battler.hidden || self.do_not_draw {
            return;
        }
        let sprite = &mut self.sprite;
        sprite.tone = game.screen.tone();
        sprite.flash = battler.flash_color();
        facing::flip(sprite, self.fixed_facing);
        let step = 256 / self.images.len() as i32;
        let opacities = (1..).map(|number| step * number);
        for (&(x, y), opacity) in self.images.iter().rev().zip(opacities) {
            (sprite.x, sprite.y) = (x, y);
            sprite.set_opacity(opacity.min(255));
            sprite.draw(game, dst);
        }
    }

    /// The battle animation that is the pose: `BattleAnimationBattler::Draw`
    pub fn draw_animation(&mut self, game: &Game, dst: &mut Bitmap) {
        let Some(PoseAnimation {
            animation, cells, ..
        }) = &mut self.animation
        else {
            return;
        };
        let Some(data) = data_of(game, animation).filter(|_| !animation.is_done()) else {
            return;
        };
        let battler = BattlerId::Actor(self.actor_id);
        let (place, flash) = if data.scope == Animation::SCOPE_SCREEN {
            let place = spriteset_battle::screen_animation_place(&game.env);
            (place, animation.flash)
        } else {
            let place = spriteset_battle::display_position(game, battler);
            (place, game.battler_data(battler).flash_color())
        };
        cells.sprite.flash = flash;
        cells.draw_at(game, data, animation.real_frame(), place, dst);
    }
}
