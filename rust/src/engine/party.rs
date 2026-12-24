//! The party with its items, gold and timers: `src/game_party.cpp`.

use super::actors::Actor;
use super::env::{Env, FPS};
use super::game::Game;
use super::{output, player};
use crate::lcf::{self, SaveInventory, State};

#[derive(Default)]
pub struct Party {
    pub data: SaveInventory,
}

impl Party {
    /// `GetActor(index)`: the ID of a member.
    pub fn actor_id(&self, index: usize) -> Option<i32> {
        self.data.party.get(index).map(|id| i32::from(*id))
    }

    /// `GetActors`
    pub fn actor_ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.data.party.iter().map(|id| i32::from(*id))
    }

    pub fn is_actor_in_party(&self, actor_id: i32) -> bool {
        self.actor_ids().any(|id| id == actor_id)
    }

    /// Without the equipped ones; see [`equipped_item_count`].
    pub fn item_count(&self, item_id: i32) -> i32 {
        let ids = &self.data.item_ids;
        let index = ids.partition_point(|id| i32::from(*id) < item_id);
        match (ids.get(index), self.data.item_counts.get(index)) {
            (Some(id), Some(count)) if i32::from(*id) == item_id => i32::from(*count),
            _ => 0,
        }
    }

    /// `GetMaxItemCount`
    pub fn max_item_count(env: &Env, item_id: i32) -> i32 {
        match lcf::element(&env.db.items, item_id) {
            Some(item) if item.easyrpg_max_count != -1 => item.easyrpg_max_count,
            _ => env.max_item_count(),
        }
    }

    pub fn add_item(&mut self, env: &Env, item_id: i32, amount: i32) {
        if lcf::element(&env.db.items, item_id).is_none() {
            output::debug(format_args!(
                "Can't add item to party. {item_id} is not a valid item ID."
            ));
            return;
        }
        let limit = Self::max_item_count(env, item_id);
        let data = &mut self.data;
        let ids = &data.item_ids;
        let index = ids.partition_point(|id| i32::from(*id) < item_id);
        if ids.get(index).is_none_or(|id| i32::from(*id) != item_id) {
            if amount > 0 {
                data.item_ids.insert(index, item_id as i16);
                data.item_counts.insert(index, amount.min(limit) as u8);
                data.item_usage.insert(index, 0);
            }
            return;
        }
        let total = i32::from(data.item_counts[index]).wrapping_add(amount);
        if total <= 0 {
            data.item_ids.remove(index);
            data.item_counts.remove(index);
            data.item_usage.remove(index);
            return;
        }
        data.item_counts[index] = total.min(limit) as u8;
        // Only losing an item starts its uses anew
        if amount < 0 {
            data.item_usage[index] = 0;
        }
    }

    pub fn remove_item(&mut self, env: &Env, item_id: i32, amount: i32) {
        self.add_item(env, item_id, amount.wrapping_neg());
    }

    pub fn gain_gold(&mut self, env: &Env, value: i32) {
        let gold = self.data.gold.wrapping_add(value);
        self.data.gold = gold.max(0).min(env.max_gold_value());
    }

    pub fn timer_frames(&self, which: usize) -> i32 {
        match which {
            0 => self.data.timer1_frames,
            1 => self.data.timer2_frames,
            _ => 0,
        }
    }

    pub fn timer_seconds(&self, which: usize) -> i32 {
        self.timer_frames(which) / FPS
    }

    /// `GetTimerVisible`: a timer can be only for maps.
    pub fn is_timer_visible(&self, which: usize, in_battle: bool) -> bool {
        let data = &self.data;
        let (visible, battle) = match which {
            0 => (data.timer1_visible, data.timer1_battle),
            1 => (data.timer2_visible, data.timer2_battle),
            _ => return false,
        };
        visible && (battle || !in_battle)
    }

    /// The map has to be refreshed after this.
    fn set_timer_frames(&mut self, which: usize, seconds: i32) -> bool {
        let frames = seconds.wrapping_mul(FPS).wrapping_add(FPS - 1);
        match which {
            0 => self.data.timer1_frames = frames,
            1 => self.data.timer2_frames = frames,
            _ => return false,
        }
        true
    }

    pub fn start_timer(&mut self, which: usize, visible: bool, battle: bool) {
        let data = &mut self.data;
        let (active, shown, in_battle) = match which {
            0 => (
                &mut data.timer1_active,
                &mut data.timer1_visible,
                &mut data.timer1_battle,
            ),
            1 => (
                &mut data.timer2_active,
                &mut data.timer2_visible,
                &mut data.timer2_battle,
            ),
            _ => return,
        };
        (*active, *shown, *in_battle) = (true, visible, battle);
    }

    pub fn stop_timer(&mut self, which: usize) {
        let data = &mut self.data;
        let (active, visible) = match which {
            0 => (&mut data.timer1_active, &mut data.timer1_visible),
            1 => (&mut data.timer2_active, &mut data.timer2_visible),
            _ => return,
        };
        (*active, *visible) = (false, false);
    }
}

/// `SetupNewGame`: the members from the database.
pub fn setup_new_game(game: &mut Game) {
    game.party.data.party = game.env.db.system.party.clone();
    remove_invalid_data(game);
}

/// `RemoveInvalidData`: members and items that the database does not have
fn remove_invalid_data(game: &mut Game) {
    let data = &mut game.party.data;
    data.party.retain(|id| {
        let exists = game.actors.get(i32::from(*id)).is_some();
        if !exists {
            output::debug(format_args!("Removing invalid party member {id}"));
        }
        exists
    });
    for index in (0..data.item_ids.len()).rev() {
        let id = data.item_ids[index];
        if lcf::element(&game.env.db.items, i32::from(id)).is_some() {
            continue;
        }
        output::debug(format_args!("Removing invalid item {id} from party"));
        data.item_ids.remove(index);
        if index < data.item_counts.len() {
            data.item_counts.remove(index);
        }
        if index < data.item_usage.len() {
            data.item_usage.remove(index);
        }
    }
}

/// `SetTimer`
pub fn set_timer(game: &mut Game, which: usize, seconds: i32) {
    if game.party.set_timer_frames(which, seconds) {
        game.map.set_need_refresh(true);
    }
}

/// `AddActor`: also changes the graphic of the player.
pub fn add_actor(game: &mut Game, actor_id: i32) {
    if game.actors.get(actor_id).is_none()
        || game.party.is_actor_in_party(actor_id)
        || game.party.data.party.len() >= 4
    {
        return;
    }
    game.party.data.party.push(actor_id as i16);
    player::reset_graphic(game);
}

pub fn remove_actor(game: &mut Game, actor_id: i32) {
    let party = &mut game.party.data.party;
    let Some(index) = party.iter().position(|id| i32::from(*id) == actor_id) else {
        return;
    };
    party.remove(index);
    player::reset_graphic(game);
}

/// `GetEquippedItemCount`: by the members of the party.
pub fn equipped_item_count(game: &Game, item_id: i32) -> i32 {
    if item_id < 0 {
        return 0;
    }
    (game.party.actor_ids())
        .filter_map(|actor| game.actors.get(actor))
        .map(|actor| actor.equipped_item_count(item_id))
        .sum()
}

/// `IsAnyActive`: someone can still act. The original chooses one of them for that and so takes
/// a random number if there is any.
pub fn is_any_active(game: &mut Game) -> bool {
    let active = (game.party.actor_ids())
        .filter_map(|id| game.actors.get(id))
        .filter(|actor| !actor.is_dead())
        .count() as i32;
    if active == 0 {
        return false;
    }
    game.rand.number(0, active - 1);
    true
}

pub fn inc_steps(game: &mut Game) {
    game.party.data.steps += 1;
}

/// Hurts the party by its states after a step; true if the screen flashes.
pub fn apply_state_damage(game: &mut Game) -> bool {
    let Game {
        party, actors, env, ..
    } = game;
    let steps = party.data.steps;
    let mut damage = false;
    // In the order of the states, each for all members that have it
    for (state_id, state) in (1..).zip(&env.db.states) {
        let has = |actor: Option<&Actor>| actor.is_some_and(|a| a.has_state(state_id));
        if !party.actor_ids().any(|id| has(actors.get(id))) {
            continue;
        }
        let due = |every: i32, value: i32| every > 0 && value > 0 && steps % every == 0;
        if due(state.hp_change_map_steps, state.hp_change_map_val) {
            for id in party.actor_ids() {
                let Some(actor) = actors.get_mut(id).filter(|a| a.has_state(state_id)) else {
                    continue;
                };
                match state.hp_change_type {
                    State::CHANGE_TYPE_LOSE => {
                        actor.change_hp(env, -state.hp_change_map_val, false);
                        damage = true;
                    }
                    State::CHANGE_TYPE_GAIN => {
                        actor.change_hp(env, state.hp_change_map_val, false);
                    }
                    _ => {}
                }
            }
        }
        if due(state.sp_change_map_steps, state.sp_change_map_val) {
            for id in party.actor_ids() {
                let Some(actor) = actors.get_mut(id).filter(|a| a.has_state(state_id)) else {
                    continue;
                };
                match state.sp_change_type {
                    State::CHANGE_TYPE_LOSE => {
                        actor.change_sp(env, -state.sp_change_map_val);
                        damage = true;
                    }
                    State::CHANGE_TYPE_GAIN => actor.change_sp(env, state.sp_change_map_val),
                    _ => {}
                }
            }
        }
    }
    damage
}

/// One frame of both timers. Events can ask for the seconds.
pub fn update_timers(game: &mut Game) {
    let battle = game.is_battle_running();
    let mut seconds_changed = false;
    for which in 0..2 {
        let data = &mut game.party.data;
        let (active, in_battle, frames) = match which {
            0 => (
                data.timer1_active,
                data.timer1_battle,
                &mut data.timer1_frames,
            ),
            _ => (
                data.timer2_active,
                data.timer2_battle,
                &mut data.timer2_frames,
            ),
        };
        if active && (in_battle || !battle) && *frames > 0 {
            *frames -= 1;
            seconds_changed |= *frames % FPS == FPS - 1;
            if *frames < FPS {
                game.party.stop_timer(which);
            }
        }
    }
    if seconds_changed {
        game.map.set_need_refresh(true);
    }
}

pub fn setup_from_save(_game: &mut Game, _save: SaveInventory) {
    todo!("M4: game_party.cpp SetupFromSave")
}
