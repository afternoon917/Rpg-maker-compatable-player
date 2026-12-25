//! What is seen and heard of an action: animations, poses, texts and sounds.

use super::{Algorithm, Kind, weapons};
use crate::engine::battler::{BattlerId, Weapon};
use crate::engine::env::Env;
use crate::engine::game::Game;
use crate::engine::system::Sfx;
use crate::engine::{algo, battle, terms};
use crate::lcf::{self, BattlerAnimation, BattlerAnimationItemSkill, Item, Skill, Sound};

fn system_se(game: &Game, which: Sfx) -> Option<Sound> {
    Some(game.system.system_se(&game.env, which).clone())
}

impl Algorithm {
    /// The skill of the action
    fn db_skill<'a>(&self, env: &'a Env) -> Option<&'a Skill> {
        match self.kind {
            Kind::Skill { skill_id, .. } => lcf::element(&env.db.skills, skill_id),
            _ => None,
        }
    }

    /// The item of the action, also that of a skill
    fn db_item<'a>(&self, env: &'a Env) -> Option<&'a Item> {
        match self.kind {
            Kind::Skill { item_id, .. } => lcf::element(&env.db.items, item_id?),
            Kind::Item { item_id } => lcf::element(&env.db.items, item_id),
            _ => None,
        }
    }

    /// `GetAnimationId(i)`: 0 for none
    pub fn animation_id(&self, game: &Game, index: i32) -> i32 {
        let env = &game.env;
        match (&self.kind, self.source) {
            (Kind::Normal(_), BattlerId::Actor(id)) => {
                let actor = game.actors.get(id);
                let weapons = actor.map(|actor| weapons(env, actor, self.weapon()));
                let place = usize::try_from(index).unwrap_or(usize::MAX);
                match weapons.and_then(|weapons| *weapons.get(place)?) {
                    Some(weapon) => weapon.animation_id,
                    // `GetUnarmedBattleAnimationId`
                    None if index == 0 => {
                        let actor = lcf::element(&env.db.actors, id);
                        actor.map_or(0, |actor| actor.unarmed_animation)
                    }
                    None => 0,
                }
            }
            (Kind::Normal(_), BattlerId::Enemy(enemy)) => {
                if env.has_rpg2k_battle_system() || env.db.animations.is_empty() {
                    return 0;
                }
                let enemy = &game.battle.enemies[enemy];
                enemy.db(env).maniac_unarmed_animation
            }
            _ => match self.db_skill(env) {
                Some(skill) if index == 0 && algo::is_normal_or_subskill(skill) => {
                    skill.animation_id
                }
                _ => 0,
            },
        }
    }

    /// `PlayAnimation`: at all targets, or only at those that came later. Returns its frames.
    pub fn play_animation(
        &self,
        game: &mut Game,
        animation_id: i32,
        sound_only: bool,
        cutoff: i32,
        invert: bool,
    ) -> i32 {
        if animation_id == 0 {
            return 0;
        }
        let first = if self.num_original_targets < self.targets.len() {
            self.num_original_targets
        } else {
            0
        };
        let mut targets = self.targets[first..].to_vec();
        targets.retain(|&target| {
            let battler = game.battler(target);
            let is_dead_actor = !target.is_enemy() && battler.is_dead();
            !battler.is_hidden() && (is_dead_actor || self.is_target_valid(game, target))
        });
        battle::show_battle_animation(game, animation_id, targets, sound_only, cutoff, invert)
    }

    /// `GetStartMessage`: a line of the message at the start, empty without one
    pub fn start_message(&self, game: &Game, line: i32) -> String {
        let env = &game.env;
        let source = game.battler(self.source);
        let is_2k = env.has_rpg2k_battle_system();
        if let Some(skill) = self.db_skill(env)
            && self.db_item(env).is_none_or(|item| item.using_message != 0)
        {
            let target = self.original_single_target().map(|id| game.battler(id));
            return match (line, is_2k) {
                (0, false) => terms::skill_start_message_2k3(env, source, target, skill),
                (0, true) if !skill.using_message1.is_empty() => {
                    terms::skill_first_start_message_2k(env, source, target, skill)
                }
                (0, true) => terms::skill_second_start_message_2k(env, source, target, skill),
                (1, true) if !skill.using_message2.is_empty() => {
                    terms::skill_second_start_message_2k(env, source, target, skill)
                }
                _ => String::new(),
            };
        }
        if line != 0 {
            return String::new();
        }
        if let Some(item) = self.db_item(env) {
            return if is_2k {
                terms::item_start_message_2k(env, source, item)
            } else {
                terms::item_start_message_2k3(env, source, item)
            };
        }
        if is_2k {
            return match self.kind {
                Kind::Normal(_) => terms::normal_attack_start_message_2k(env, source),
                Kind::Defend => terms::defend_start_message_2k(env, source),
                Kind::Observe => terms::observe_start_message_2k(env, source),
                Kind::Charge => terms::charge_up_start_message_2k(env, source),
                Kind::SelfDestruct => terms::self_destruct_start_message_2k(env, source),
                Kind::Escape => terms::escape_start_message_2k(env, source),
                Kind::Transform { new_enemy_id } => {
                    let new_enemy = lcf::element(&env.db.enemies, new_enemy_id);
                    terms::transform_start_message(env, source, new_enemy)
                }
                _ => String::new(),
            };
        }
        if !self.source.is_enemy() {
            return String::new();
        }
        match &self.kind {
            Kind::Normal(normal) if normal.hits_multiplier == 2 => {
                terms::double_attack_start_message_2k3(env, source)
            }
            Kind::Defend => terms::defend_start_message_2k3(env, source),
            Kind::Observe => terms::observe_start_message_2k3(env, source),
            Kind::Charge => terms::charge_up_start_message_2k3(env, source),
            Kind::SelfDestruct => terms::self_destruct_start_message_2k3(env, source),
            Kind::Escape => terms::escape_start_message_2k3(env, source),
            _ => String::new(),
        }
    }

    /// `GetFailureMessage`. Empty without a target, where the original crashes.
    pub fn failure_message(&self, game: &Game) -> String {
        let env = &game.env;
        let Some(target) = self.target() else {
            return String::new();
        };
        let (source, target) = (game.battler(self.source), game.battler(target));
        match self.db_skill(env) {
            Some(skill) => terms::skill_failure_message(env, source, target, skill),
            None => terms::physical_failure_message(env, source, target),
        }
    }

    /// `GetSourcePose`: a number of `lcf::BattlerAnimation::POSE_...`
    pub fn source_pose(&self, game: &Game) -> i32 {
        match self.kind {
            Kind::Normal(_) if self.weapon() == Weapon::Secondary => {
                BattlerAnimation::POSE_ATTACK_LEFT
            }
            Kind::Normal(_) => BattlerAnimation::POSE_ATTACK_RIGHT,
            Kind::Skill { .. } => {
                let data = self.skill_animation_data(&game.env);
                data.map_or(BattlerAnimation::POSE_SKILL, |data| data.pose)
            }
            Kind::Item { .. } => BattlerAnimation::POSE_ITEM,
            Kind::Defend => BattlerAnimation::POSE_DEFEND,
            Kind::Escape => BattlerAnimation::POSE_WALK_RIGHT,
            _ => BattlerAnimation::POSE_IDLE,
        }
    }

    /// The entry of the actor who acts in a list with one for each actor of the database
    fn of_source<'a>(
        &self,
        list: &'a [BattlerAnimationItemSkill],
    ) -> Option<&'a BattlerAnimationItemSkill> {
        match self.source {
            BattlerId::Actor(id) => lcf::element(list, id),
            BattlerId::Enemy(_) => None,
        }
    }

    fn skill_animation_data<'a>(&self, env: &'a Env) -> Option<&'a BattlerAnimationItemSkill> {
        self.of_source(&self.db_skill(env)?.battler_animation_data)
    }

    /// `GetCBAMovement`: a `BattlerAnimationItemSkill::MOVEMENT_...`
    pub fn cba_movement(&self, game: &Game) -> i32 {
        let env = &game.env;
        let data = match self.kind {
            Kind::Normal(_) => self.weapon_animation_data(game),
            Kind::Skill { .. } => self.skill_animation_data(env),
            Kind::Item { .. } => {
                (self.db_item(env)).and_then(|item| self.of_source(&item.animation_data))
            }
            _ => None,
        };
        data.map_or(BattlerAnimationItemSkill::MOVEMENT_NONE, |data| {
            data.movement
        })
    }

    /// `GetCBAAfterimage`: a `BattlerAnimationItemSkill::AFTERIMAGE_...`
    pub fn cba_afterimage(&self, game: &Game) -> i32 {
        let data = match self.kind {
            Kind::Normal(_) => self.weapon_animation_data(game),
            Kind::Skill { .. } => self.skill_animation_data(&game.env),
            _ => None,
        };
        data.map_or(BattlerAnimationItemSkill::AFTERIMAGE_NONE, |data| {
            data.after_image
        })
    }

    /// `GetWeaponAnimationData`
    pub fn weapon_animation_data<'a>(
        &self,
        game: &'a Game,
    ) -> Option<&'a BattlerAnimationItemSkill> {
        self.of_source(&self.weapon_data(game)?.animation_data)
    }

    /// `GetWeaponData`: the weapon of a normal attack of an actor
    pub fn weapon_data<'a>(&self, game: &'a Game) -> Option<&'a Item> {
        match (&self.kind, self.source) {
            (Kind::Normal(_), BattlerId::Actor(id)) => {
                weapons(&game.env, game.actors.get(id)?, self.weapon())[0]
            }
            _ => None,
        }
    }

    /// `GetStartSe`
    pub fn start_se(&self, game: &Game) -> Option<Sound> {
        let env = &game.env;
        match self.kind {
            Kind::Normal(_) if env.has_rpg2k_battle_system() && self.source.is_enemy() => {
                system_se(game, Sfx::EnemyAttacks)
            }
            Kind::Skill { .. } => {
                let skill = self.db_skill(env)?;
                (skill.r#type == Skill::TYPE_SWITCH).then(|| skill.sound_effect.clone())
            }
            Kind::Item { .. } => {
                let has_sound = [Item::TYPE_MEDICINE, Item::TYPE_SWITCH];
                let item = self.db_item(env)?;
                (has_sound.contains(&item.r#type)).then(|| system_se(game, Sfx::UseItem))?
            }
            Kind::SelfDestruct => system_se(game, Sfx::EnemyKill),
            Kind::Escape if self.source.is_enemy() => system_se(game, Sfx::Escape),
            _ => None,
        }
    }

    pub fn failure_se(&self, game: &Game) -> Option<Sound> {
        match self.db_skill(&game.env) {
            Some(skill) if skill.failure_message != 3 => None,
            _ => system_se(game, Sfx::Evasion),
        }
    }
}
