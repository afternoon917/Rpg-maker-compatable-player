//! An enemy in a battle: `src/game_enemy.cpp`.

use std::f64::consts::PI;
use std::sync::LazyLock;

use super::battler::{Battler, BattlerData, BattlerMut, Weapon};
use super::env::Env;
use super::game::Game;
use super::rand::Rand;
use super::runtime_patches::Scaling;
use super::view::sprite_enemy;
use super::{output, state};
use crate::lcf::{self, TroopMember};

/// Frames of what is seen when an enemy is hit or leaves
pub const BLINK_FRAMES: i32 = 20;
pub const EXPLODE_FRAMES: i32 = 20;
pub const DEATH_FRAMES: i32 = 36;

/// `makeDummyEnemy`: stands for an enemy that the database does not have. It cannot be seen.
static DUMMY: LazyLock<lcf::Enemy> = LazyLock::new(|| lcf::Enemy {
    id: 1,
    ..Default::default()
});

#[derive(Clone, Debug)]
pub struct Enemy {
    pub battle: BattlerData,
    /// `GetId`: ID in the database, 1 if there is no such enemy. [`Enemy::db`] has the entry.
    pub enemy_id: i32,
    /// The database does not have the enemy.
    pub is_dummy: bool,
    /// The entry of the troop that it comes from
    pub member: TroopMember,
    /// What a patch makes of its parameters
    pub scaling: Scaling,
    /// Turns by state
    pub states: Vec<i16>,
    pub hp: i32,
    pub sp: i32,
    pub blink_timer: i32,
    pub death_timer: i32,
    pub explode_timer: i32,
}

impl Enemy {
    #[cfg(test)]
    pub fn new(env: &Env, rand: &mut Rand, member: &TroopMember) -> Self {
        Self::with_scaling(env, rand, member, Scaling::default())
    }

    /// `Game_Enemy(TroopMember)`. Takes a random number for its counter of frames.
    pub fn with_scaling(
        env: &Env,
        rand: &mut Rand,
        member: &TroopMember,
        scaling: Scaling,
    ) -> Self {
        let mut enemy = Self {
            battle: BattlerData::default(),
            enemy_id: 0,
            is_dummy: true,
            member: member.clone(),
            scaling,
            states: Vec::new(),
            hp: 0,
            sp: 0,
            blink_timer: 0,
            death_timer: 0,
            explode_timer: 0,
        };
        enemy.become_enemy(env, member.enemy_id);
        let battler = Battler::Enemy(&enemy);
        (enemy.hp, enemy.sp) = (battler.max_hp(env), battler.max_sp(env));
        BattlerMut::Enemy(&mut enemy).reset_battle(rand);
        enemy.battle.hidden = member.invisible;
        enemy.battle.position = (member.x, member.y);
        enemy
    }

    /// `GetDbEnemy`
    pub fn db<'a>(&self, env: &'a Env) -> &'a lcf::Enemy {
        lcf::element(&env.db.enemies, self.enemy_id)
            .filter(|_| !self.is_dummy)
            .unwrap_or(&DUMMY)
    }

    /// `IsFlying`: hovers up and down.
    pub fn is_flying(&self, env: &Env) -> bool {
        self.db(env).levitate
    }

    /// `GetFlyingOffset`
    pub fn flying_offset(&self, env: &Env) -> i32 {
        // Only the help of RPG Maker 2000 knows flying enemies
        if !env.is_rpg2k3() || !self.is_flying(env) {
            return 0;
        }
        let phase = 2.0 * PI * f64::from(self.battle.frame_counter) / 256.0;
        (phase.sin() * 4.0).round_ties_even() as i32
    }

    /// `GetBaseAttributeRate`
    pub fn base_attribute_rate(&self, env: &Env, attribute_id: i32) -> i32 {
        let rank = lcf::element(&self.db(env).attribute_ranks, attribute_id);
        rank.map_or(2, |rank| i32::from(*rank))
    }

    /// `GetStateProbability`: percent
    pub(super) fn state_probability(&self, env: &Env, state_id: i32) -> i32 {
        let rank = lcf::element(&self.db(env).state_ranks, state_id);
        state::state_rate(env, state_id, rank.map_or(1, |rank| i32::from(*rank)))
    }

    /// `GetHitChance`
    pub fn hit_chance(&self, env: &Env, _weapon: Weapon) -> i32 {
        let db = self.db(env);
        match db.easyrpg_hit {
            -1 if db.miss => 70,
            -1 => 90,
            hit => hit,
        }
    }

    /// `GetCriticalHitChance`
    pub(super) fn critical_hit_chance(&self, env: &Env) -> f32 {
        let db = self.db(env);
        if db.critical_hit {
            1.0 / db.critical_hit_chance as f32
        } else {
            0.0
        }
    }

    /// `Transform` without the picture
    fn become_enemy(&mut self, env: &Env, new_enemy_id: i32) {
        self.is_dummy = lcf::element(&env.db.enemies, new_enemy_id).is_none();
        self.enemy_id = new_enemy_id;
        if self.is_dummy {
            output::warning(format_args!("Invalid enemy ID {new_enemy_id}"));
            self.enemy_id = DUMMY.id;
        }
        // Not healed, but it gets the SP that the new one has more
        let (hp, sp) = (self.hp, self.sp.max(self.db(env).max_sp));
        let mut battler = BattlerMut::Enemy(self);
        battler.set_hp(env, hp);
        battler.set_sp(env, sp);
    }
}

/// `Transform`: into another enemy of the database, with its picture. HP and SP stay in the
/// new limits.
pub fn transform(game: &mut Game, index: usize, new_enemy_id: i32) {
    game.battle.enemies[index].become_enemy(&game.env, new_enemy_id);
    let view = game.view.battle.as_ref();
    if view.is_some_and(|view| view.enemies.contains_key(&index)) {
        sprite_enemy::refresh(game, index);
    }
}
