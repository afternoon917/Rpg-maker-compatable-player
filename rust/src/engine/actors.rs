//! The actors of the database with their state: `src/game_actors.cpp` and `src/game_actor.cpp`.
//!
//! `Game_Battler` is not a type here. What an actor needs of it on the map is a method of
//! `Actor`; M5 moves what enemies share to a common place and adds the state of a battle.

use super::env::Env;
use super::game::Game;
use super::pending_message::PendingMessage;
use crate::lcf::{self, SaveActor};

/// All actors, made at the start of a game. The index is the ID minus 1.
#[derive(Default)]
pub struct Actors {
    pub list: Vec<Actor>,
}

pub struct Actor {
    /// Names, graphics and other values that are empty or 0 stand for those of the database.
    pub data: SaveActor,
    /// Experience needed for each level
    pub exp_list: Vec<i32>,
}

impl Actors {
    pub fn new(env: &Env) -> Self {
        let actors = env.db.actors.iter();
        Self {
            list: actors.map(|actor| Actor::new(env, actor.id)).collect(),
        }
    }

    pub fn get(&self, actor_id: i32) -> Option<&Actor> {
        lcf::element(&self.list, actor_id)
    }

    pub fn get_mut(&mut self, actor_id: i32) -> Option<&mut Actor> {
        let index = usize::try_from(actor_id).ok()?.checked_sub(1)?;
        self.list.get_mut(index)
    }

    pub fn save_data(&self) -> Vec<SaveActor> {
        self.list.iter().map(|actor| actor.data.clone()).collect()
    }

    pub fn set_save_data(&mut self, env: &Env, save: Vec<SaveActor>) {
        todo!("M4: game_actors.cpp SetSaveData")
    }
}

/// `Game_Actor::...Type` for changes of the parameters
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    MaxHp,
    MaxSp,
    Attack,
    Defense,
    Spirit,
    Agility,
}

impl Actor {
    pub fn new(env: &Env, actor_id: i32) -> Self {
        todo!("State: game_actor.cpp Game_Actor and Init")
    }

    fn db_actor<'a>(&self, env: &'a Env) -> Option<&'a lcf::Actor> {
        lcf::element(&env.db.actors, self.data.id)
    }

    pub fn sprite_name<'a>(&'a self, env: &'a Env) -> &'a str {
        if !self.data.sprite_name.is_empty() {
            return &self.data.sprite_name;
        }
        self.db_actor(env)
            .map_or("", |actor| actor.character_name.as_str())
    }

    pub fn sprite_index(&self, env: &Env) -> i32 {
        if !self.data.sprite_name.is_empty() {
            return self.data.sprite_id;
        }
        self.db_actor(env).map_or(0, |actor| actor.character_index)
    }

    pub fn sprite_transparency(&self) -> i32 {
        self.data.transparency
    }

    pub fn name<'a>(&'a self, env: &'a Env) -> &'a str {
        todo!("State")
    }

    pub fn title<'a>(&'a self, env: &'a Env) -> &'a str {
        todo!("State")
    }

    pub fn max_hp(&self, env: &Env) -> i32 {
        todo!("State")
    }

    pub fn max_sp(&self, env: &Env) -> i32 {
        todo!("State")
    }

    pub fn atk(&self, env: &Env) -> i32 {
        todo!("State")
    }

    pub fn def(&self, env: &Env) -> i32 {
        todo!("State")
    }

    pub fn spi(&self, env: &Env) -> i32 {
        todo!("State")
    }

    pub fn agi(&self, env: &Env) -> i32 {
        todo!("State")
    }

    pub fn is_dead(&self) -> bool {
        self.has_state(lcf::State::DEATH_ID)
    }

    pub fn has_state(&self, state_id: i32) -> bool {
        lcf::element(&self.data.status, state_id).is_some_and(|turns| *turns > 0)
    }

    /// `ChangeHp`: the real change. `lethal` allows 0.
    pub fn change_hp(&mut self, env: &Env, hp: i32, lethal: bool) -> i32 {
        todo!("State")
    }

    pub fn change_sp(&mut self, env: &Env, sp: i32) {
        todo!("State")
    }

    pub fn add_state(&mut self, env: &Env, state_id: i32, allow_battle_states: bool) -> bool {
        todo!("State")
    }

    pub fn remove_state(&mut self, env: &Env, state_id: i32, always_remove: bool) -> bool {
        todo!("State")
    }

    pub fn full_heal(&mut self, env: &Env) {
        todo!("State")
    }

    /// `GetItemCount`: how often the item is equipped.
    pub fn equipped_item_count(&self, item_id: i32) -> i32 {
        let equipped = self.data.equipped.iter();
        equipped.filter(|id| i32::from(**id) == item_id).count() as i32
    }

    pub fn is_skill_learned(&self, skill_id: i32) -> bool {
        todo!("State")
    }

    /// `PreventsTerrainDamage`: by armor or states.
    pub fn prevents_terrain_damage(&self, env: &Env) -> bool {
        todo!("State")
    }

    pub fn calculate_exp(&self, level: i32) -> i32 {
        todo!("State")
    }
}

/// `ChangeExp`. The caller has the message where the new levels and skills are told; it
/// gives it to the window when all actors are done.
pub fn change_exp(game: &mut Game, actor_id: i32, exp: i32, message: Option<&mut PendingMessage>) {
    todo!("State")
}

pub fn change_level(
    game: &mut Game,
    actor_id: i32,
    level: i32,
    message: Option<&mut PendingMessage>,
) {
    todo!("State")
}

/// False if the skill does not exist or was there already.
pub fn learn_skill(
    game: &mut Game,
    actor_id: i32,
    skill_id: i32,
    message: Option<&mut PendingMessage>,
) -> bool {
    todo!("State")
}

/// `ChangeEquipment`: takes the item out of the inventory and puts the old one back.
pub fn change_equipment(game: &mut Game, actor_id: i32, equip_type: i32, item_id: i32) {
    todo!("State")
}
