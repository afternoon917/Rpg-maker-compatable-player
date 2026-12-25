//! How actors go to their targets and back (`CBAInit`, `CBAMove`: custom battle animations),
//! and how their weapons fly.

use std::f64::consts::PI;

use super::super::SceneBattle2k3;
use super::{ActionReturn, ActionState, MOVE_FRAMES};
use crate::engine::algorithm::{Algorithm, Kind};
use crate::engine::battle;
use crate::engine::battler::{BattlerId, Side};
use crate::engine::game::Game;
use crate::engine::view::list::Id;
use crate::engine::view::sprite_actor::{self, LoopState, state as pose};
use crate::engine::view::sprite_weapon::SpriteWeapon;
use crate::engine::view::spriteset_battle;
use crate::lcf::{BattlerAnimation, BattlerAnimationItemSkill, Item};

/// How far `MOVEMENT_STEP` and `MOVEMENT_JUMP` go, and twice the height of the jump
const STEP: i32 = 25;

/// How an actor moves to its target and back, and the weapons that fly
#[derive(Default)]
pub(in super::super) struct Cba {
    /// `cba_action`: whose way it is, `None` if nobody has to go back. The original keeps the
    /// action, of which only this matters after the start.
    pub mover: Option<Mover>,
    /// `cba_direction_back`
    pub is_back: bool,
    pub move_frame: i32,
    pub start_pos: (i32, i32),
    pub end_pos: (i32, i32),
    /// Whom the flying weapons go to. Their pictures are `view.battle.ranged_weapons`, in the
    /// same order.
    pub ranged_targets: Vec<BattlerId>,
    /// Where they all go instead, for a weapon with `Item::TARGET_CENTER`
    pub ranged_center: (i32, i32),
    pub ranged_move_frame: i32,
    /// `cba_num_ranged_weapon_move_frames`
    pub ranged_move_frames: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct Mover {
    pub source: BattlerId,
    /// `BattlerAnimationItemSkill::MOVEMENT_...`
    pub movement: i32,
}

impl SceneBattle2k3 {
    /// Whether the actor goes to its target. Then `cba` knows it from now on.
    pub(super) fn starts_way(&mut self, game: &Game, action: &Algorithm) -> bool {
        let movement = action.cba_movement(game);
        if movement == BattlerAnimationItemSkill::MOVEMENT_NONE {
            return false;
        }
        let source = action.source;
        self.cba.mover = Some(Mover { source, movement });
        self.cba.is_back = false;
        true
    }

    /// `CBAInit`: `action` is the one of `cba.mover`.
    pub(in super::super) fn cba_init(&mut self, game: &mut Game, action: &Algorithm) {
        self.cba.move_frame = 0;
        let Some(mover) = &mut self.cba.mover else {
            // Only the second weapon has a way, so nobody has left. The original crashes.
            self.cba.move_frame = MOVE_FRAMES;
            return;
        };
        // Two weapons can have two ways
        let movement = action.cba_movement(game);
        mover.movement = movement;
        let source = mover.source;
        let BattlerId::Actor(actor_id) = source else {
            return;
        };

        let goes_to_target = movement == BattlerAnimationItemSkill::MOVEMENT_MOVE;
        let number = if !self.cba.is_back {
            pose::WALKING_LEFT
        } else if matches!(action.kind, Kind::Normal(_)) || goes_to_target {
            pose::WALKING_RIGHT
        } else {
            pose::WALKING_LEFT
        };
        sprite_actor::set_animation_state(game, actor_id, number, LoopState::Loop, 0);

        if !self.cba.is_back {
            let data = game.battler_data(source);
            self.cba.start_pos = data.position;
            if goes_to_target
                && let Some(target) = action.target()
                && let Some((width, _)) = spriteset_battle::sprite_size(game, target)
            {
                let (x, y) = game.battler_data(target).position;
                let side = if data.direction_flipped { -1 } else { 1 };
                self.cba.end_pos = (x.wrapping_add(side * (width / 2)), y);
            }
        }

        if movement != BattlerAnimationItemSkill::MOVEMENT_NONE {
            let has_afterimage =
                action.cba_afterimage(game) == BattlerAnimationItemSkill::AFTERIMAGE_ADD;
            if let Some(sprite) = sprite_actor::sprite_mut(game, actor_id) {
                sprite.set_afterimage_amount(if has_afterimage { 3 } else { 0 });
            }
        }
    }

    /// `CBAMove`
    pub(in super::super) fn cba_move(&mut self, game: &mut Game) {
        let cba = &mut self.cba;
        let Some(Mover { source, movement }) = cba.mover else {
            return;
        };
        if cba.move_frame < MOVE_FRAMES {
            // Twice in each frame, as RPG_RT
            cba.move_frame += 2;
            let frame = if cba.is_back {
                (MOVE_FRAMES - cba.move_frame).max(0)
            } else {
                cba.move_frame.min(MOVE_FRAMES)
            };
            let data = game.battler_data_mut(source);
            let is_flipped = data.direction_flipped;
            data.position = place_on_way(cba.start_pos, cba.end_pos, movement, is_flipped, frame);
            spriteset_battle::reset_z(game, source);
        }
        if cba.move_frame >= MOVE_FRAMES
            && let BattlerId::Actor(actor_id) = source
        {
            if let Some(sprite) = sprite_actor::sprite_mut(game, actor_id) {
                sprite.do_afterimage_fade();
            }
            if cba.is_back {
                sprite_actor::do_idle_animation(game, actor_id);
                cba.mover = None;
            }
        }
    }

    /// `ProcessBattleActionCBAMove`
    pub(super) fn process_cba_move(&mut self, game: &mut Game) -> ActionReturn {
        self.cba_move(game);
        if self.cba.move_frame >= MOVE_FRAMES {
            self.battle_action_state = if self.cba.is_back {
                ActionState::PostAction
            } else {
                ActionState::StartAnimation
            };
        }
        ActionReturn::Wait
    }

    /// `ProcessBattleActionCBARangedWeaponInit`
    pub(super) fn ranged_weapon_init(
        &mut self,
        game: &mut Game,
        action: &Algorithm,
    ) -> ActionReturn {
        self.cba.ranged_move_frame = 0;
        self.cba.ranged_targets.clear();
        if let Some(view) = &mut game.view.battle {
            view.ranged_weapons.clear();
        }
        if let (BattlerId::Actor(actor_id), Kind::Normal(_)) = (action.source, &action.kind)
            && let Some(data) = action.weapon_animation_data(game)
        {
            let animation_id = data.ranged_animation_id.wrapping_add(1);
            self.cba.ranged_move_frames = data.ranged_speed.wrapping_add(1).wrapping_mul(20);
            self.cba.ranged_targets = self.ranged_targets(game, action);

            let is_left = action.source_pose(game) == BattlerAnimation::POSE_ATTACK_LEFT;
            for index in 0..self.cba.ranged_targets.len() {
                let mut weapon = SpriteWeapon::new(game, actor_id);
                weapon.set_weapon_animation(animation_id);
                weapon.set_ranged(true);
                weapon.start_attack(game, is_left);
                weapon.update(game);
                if let Some(view) = &mut game.view.battle {
                    view.ranged_weapons.push(weapon);
                    game.view.list.add(Id::RangedWeapon(index));
                }
            }
        }
        self.battle_action_state = ActionState::CbaRangedWeaponMove;
        ActionReturn::Wait
    }

    /// Whom a weapon flies to. One that hits all can fly to one, to all or between them.
    fn ranged_targets(&mut self, game: &Game, action: &Algorithm) -> Vec<BattlerId> {
        let weapon = action.weapon_data(game).filter(|item| item.attack_all);
        let Some(weapon) = weapon else {
            return action.target().into_iter().collect();
        };
        match weapon.ranged_target {
            // The original crashes for one that was chosen for all enemies.
            Item::TARGET_SINGLE => action.original_single_target().into_iter().collect(),
            Item::TARGET_CENTER => {
                let enemies = battle::active_battlers(game, Side::Enemies);
                let places: Vec<_> = enemies
                    .iter()
                    .map(|enemy| game.battler_data(*enemy).position)
                    .collect();
                self.cba.ranged_center = center(&places);
                // One weapon, and nobody asks for whom
                vec![action.target().unwrap_or(action.source)]
            }
            Item::TARGET_SIMULTANEOUS => battle::active_battlers(game, Side::Enemies),
            _ => Vec::new(),
        }
    }

    /// `ProcessBattleActionCBARangedWeaponMove`
    pub(super) fn ranged_weapon_move(
        &mut self,
        game: &mut Game,
        action: &Algorithm,
    ) -> ActionReturn {
        let cba = &mut self.cba;
        if cba.ranged_move_frame < cba.ranged_move_frames {
            cba.ranged_move_frame += 1;
            let to_center = action.weapon_data(game).is_some_and(|weapon| {
                weapon.attack_all && weapon.ranged_target == Item::TARGET_CENTER
            });
            let from = game.battler_data(action.source).position;
            // They ask the game for the actor, so they are out of it meanwhile
            let view = game.view.battle.as_mut();
            let mut weapons =
                view.map_or_else(Vec::new, |view| std::mem::take(&mut view.ranged_weapons));
            for (weapon, target) in weapons.iter_mut().zip(&cba.ranged_targets) {
                let to = if to_center {
                    cba.ranged_center
                } else {
                    game.battler_data(*target).position
                };
                let part = (cba.ranged_move_frame, cba.ranged_move_frames);
                weapon.sprite.x = between(from.0, to.0, part);
                weapon.sprite.y = between(from.1, to.1, part);
                weapon.update(game);
            }
            if let Some(view) = &mut game.view.battle {
                view.ranged_weapons = weapons;
            }
        }
        if cba.ranged_move_frame >= cba.ranged_move_frames {
            if let Some(view) = &mut game.view.battle {
                view.ranged_weapons.clear();
            }
            self.battle_action_state = ActionState::Animation;
        }
        ActionReturn::Wait
    }
}

/// Where the actor is after this part of [`MOVE_FRAMES`]
pub(super) fn place_on_way(
    start: (i32, i32),
    end: (i32, i32),
    movement: i32,
    is_flipped: bool,
    frame: i32,
) -> (i32, i32) {
    let forward = if is_flipped { STEP } else { -STEP } * frame / MOVE_FRAMES;
    match movement {
        BattlerAnimationItemSkill::MOVEMENT_STEP => (start.0.wrapping_add(forward), start.1),
        BattlerAnimationItemSkill::MOVEMENT_JUMP => {
            let angle = PI * f64::from(frame) / f64::from(MOVE_FRAMES);
            let height = f64::from(-STEP) * angle.sin() / 2.0;
            let y = start.1.wrapping_add(height as i32);
            (start.0.wrapping_add(forward), y)
        }
        BattlerAnimationItemSkill::MOVEMENT_MOVE => (
            between(start.0, end.0, (frame, MOVE_FRAMES)),
            between(start.1, end.1, (frame, MOVE_FRAMES)),
        ),
        _ => start,
    }
}

/// The place after `frame` of `frames`
pub(super) fn between(from: i32, to: i32, (frame, frames): (i32, i32)) -> i32 {
    let way = to.wrapping_sub(from).wrapping_mul(frame);
    from.wrapping_add(way.wrapping_div(frames))
}

/// The middle of all enemies, 0, 0 without one. The original divides a sum that is not negative
/// in a usual game by a number without a sign.
pub(super) fn center(places: &[(i32, i32)]) -> (i32, i32) {
    let count = places.len() as u64;
    let middle = |sum: i32| match count {
        0 => sum,
        _ => (i64::from(sum) as u64 / count) as i32,
    };
    let sum = places.iter().fold((0_i32, 0_i32), |sum, place| {
        (sum.0.wrapping_add(place.0), sum.1.wrapping_add(place.1))
    });
    (middle(sum.0), middle(sum.1))
}
