//! The party with its items, gold and timers: `src/game_party.cpp`.

use super::env::Env;
use super::game::Game;
use super::output;
use crate::lcf::{self, SaveInventory};

/// Frames in a second (`DEFAULT_FPS`)
const FPS: i32 = 60;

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

    pub fn add_item(&mut self, env: &Env, item_id: i32, amount: i32) {
        todo!("State")
    }

    pub fn remove_item(&mut self, env: &Env, item_id: i32, amount: i32) {
        self.add_item(env, item_id, amount.saturating_neg());
    }

    pub fn gain_gold(&mut self, env: &Env, value: i32) {
        todo!("State")
    }

    pub fn timer_frames(&self, which: usize) -> i32 {
        match which {
            0 => self.data.timer1_frames,
            _ => self.data.timer2_frames,
        }
    }

    pub fn timer_seconds(&self, which: usize) -> i32 {
        self.timer_frames(which) / FPS
    }

    pub fn set_timer(&mut self, which: usize, seconds: i32) {
        todo!("State")
    }

    pub fn start_timer(&mut self, which: usize, visible: bool, battle: bool) {
        todo!("State")
    }

    pub fn stop_timer(&mut self, which: usize) {
        todo!("State")
    }
}

/// `SetupNewGame`: the members from the database.
pub fn setup_new_game(game: &mut Game) {
    game.party.data.party = game.env.db.system.party.clone();
    remove_invalid_data(game);
}

/// `RemoveInvalidData`: members and items that the database does not have
pub fn remove_invalid_data(game: &mut Game) {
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

/// Also changes the graphic of the player and refreshes the map.
pub fn add_actor(game: &mut Game, actor_id: i32) {
    todo!("State")
}

pub fn remove_actor(game: &mut Game, actor_id: i32) {
    todo!("State")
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
    todo!("State")
}

pub fn inc_steps(game: &mut Game) {
    game.party.data.steps += 1;
}

/// Hurts the party by its states after a step; true if the screen flashes.
pub fn apply_state_damage(game: &mut Game) -> bool {
    if game.party.data.party.is_empty() {
        return false;
    }
    todo!("State")
}

/// One frame of both timers. Events can ask for the seconds.
pub fn update_timers(game: &mut Game) {
    let battle = game.is_battle_running();
    let data = &mut game.party.data;
    let mut seconds_changed = false;
    for (active, in_battle, frames, stopped) in [
        (
            data.timer1_active,
            data.timer1_battle,
            &mut data.timer1_frames,
            0,
        ),
        (
            data.timer2_active,
            data.timer2_battle,
            &mut data.timer2_frames,
            1,
        ),
    ] {
        if active && (in_battle || !battle) && *frames > 0 {
            *frames -= 1;
            seconds_changed |= *frames % FPS == FPS - 1;
            if *frames < FPS {
                todo!("State: StopTimer({stopped})")
            }
        }
    }
    if seconds_changed {
        game.map.set_need_refresh(true);
    }
}

pub fn setup_from_save(game: &mut Game, save: SaveInventory) {
    todo!("M4: game_party.cpp SetupFromSave")
}
