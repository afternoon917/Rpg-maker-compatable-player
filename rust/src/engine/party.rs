//! The party with its items, gold and timers: `src/game_party.cpp`.

use super::actors::{self, Actor};
use super::algo;
use super::env::{Env, FPS};
use super::game::Game;
use super::scene::SceneKind;
use super::{output, player, scene_battle_2k3};
use crate::lcf::{self, Item, SaveInventory, Skill, State};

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

    /// `ConsumeItemUse`: one use of an item that can be used up.
    pub fn consume_item_use(&mut self, env: &Env, item_id: i32) {
        let Some(item) = lcf::element(&env.db.items, item_id) else {
            output::warning(format_args!("ConsumeItemUse: Invalid item ID {item_id}."));
            return;
        };
        let is_kept = (Item::TYPE_NORMAL..=Item::TYPE_ACCESSORY).contains(&item.r#type);
        // No uses means no end of them
        if is_kept || item.uses == 0 {
            return;
        }
        let data = &mut self.data;
        let ids = &data.item_ids;
        let index = ids.partition_point(|id| i32::from(*id) < item_id);
        if ids.get(index).is_none_or(|id| i32::from(*id) != item_id) {
            return;
        }
        let (Some(used), Some(count)) = (
            data.item_usage.get_mut(index),
            data.item_counts.get_mut(index),
        ) else {
            return;
        };
        *used = used.wrapping_add(1);
        if i32::from(*used) < item.uses {
            return;
        }
        if *count == 1 {
            data.item_ids.remove(index);
            data.item_counts.remove(index);
            data.item_usage.remove(index);
        } else {
            *count = count.wrapping_sub(1);
            *used = 0;
        }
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

/// `GetHighestLeveledActorWhoCanUse`
fn highest_leveled_actor_who_can_use(game: &Game, item_id: i32) -> Option<i32> {
    let mut best: Option<&Actor> = None;
    for actor in game.party.actor_ids().filter_map(|id| game.actors.get(id)) {
        if actor.can_act(&game.env)
            && actor.is_item_usable(&game.env, item_id)
            && best.is_none_or(|best| best.level() < actor.level())
        {
            best = Some(actor);
        }
    }
    best.map(|actor| actor.data.id)
}

/// `IsItemUsable`: whether the item can be used in the menu, if `target` is given by this actor.
pub fn is_item_usable(game: &Game, item_id: i32, target: Option<i32>) -> bool {
    let env = &game.env;
    if let Some(actor) = target.and_then(|id| game.actors.get(id))
        && !actor.is_item_usable(env, item_id)
    {
        return false;
    }
    let Some(item) = lcf::element(&env.db.items, item_id) else {
        output::warning(format_args!("IsItemUsable: Invalid item ID {item_id}"));
        return false;
    };
    let skill = lcf::element(&env.db.skills, item.skill_id);
    let in_battle = game.is_battle_running();
    if item.use_skill {
        // RPG_RT does not ask whether the skill is usable
        let for_party = [Skill::SCOPE_SELF, Skill::SCOPE_ALLY, Skill::SCOPE_PARTY];
        return skill.is_some_and(|skill| in_battle || for_party.contains(&skill.scope));
    }
    match item.r#type {
        Item::TYPE_MEDICINE => !in_battle || !item.occasion_field1,
        Item::TYPE_MATERIAL | Item::TYPE_BOOK => !in_battle,
        Item::TYPE_SWITCH if in_battle => item.occasion_battle,
        Item::TYPE_SWITCH => item.occasion_field2,
        Item::TYPE_SPECIAL => skill.is_some_and(|skill| {
            // Somebody has to be able to use a normal skill, but not the other kinds
            algo::is_skill_usable(game, skill, false)
                && (!algo::is_normal_or_subskill(skill)
                    || game
                        .party
                        .actor_ids()
                        .filter_map(|id| game.actors.get(id))
                        .any(|actor| actor.can_act(env) && actor.is_item_usable(env, item_id)))
        }),
        _ => false,
    }
}

/// `UseItem`: on one actor, or on all of the party without a `target`. Takes one use if the
/// item did something.
pub fn use_item(game: &mut Game, item_id: i32, target: Option<i32>) -> bool {
    let db = game.env.db.clone();
    let Some(item) = lcf::element(&db.items, item_id) else {
        output::warning(format_args!(
            "UseItem: Can't use item with invalid ID {item_id}"
        ));
        return false;
    };
    let is_equipment = (Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY).contains(&item.r#type);
    let mut skill = None;
    if item.r#type == Item::TYPE_SPECIAL || (item.use_skill && is_equipment) {
        skill = lcf::element(&db.skills, item.skill_id);
        if skill.is_none() {
            output::warning(format_args!(
                "UseItem: Can't use item {} skill with invalid ID {}",
                item.id, item.skill_id
            ));
            return false;
        }
    }
    let mut fixed_source = None;
    if skill.is_some_and(|skill| skill.scope != Skill::SCOPE_SELF) {
        fixed_source = highest_leveled_actor_who_can_use(game, item_id);
        if fixed_source.is_none() {
            return false;
        }
    }

    let targets: Vec<i32> = match target {
        Some(actor_id) => vec![actor_id],
        None => game.party.actor_ids().collect(),
    };
    let mut was_used = false;
    for actor_id in targets {
        let source_id = fixed_source.unwrap_or(actor_id);
        if is_item_usable(game, item_id, Some(source_id)) {
            was_used |= actors::use_item(game, actor_id, item_id, source_id);
        }
    }
    if was_used {
        game.party.consume_item_use(&game.env, item_id);
    }
    was_used
}

/// `UseSkill`: on one actor, or on all of the party without a `target`. The source pays if it
/// did something.
pub fn use_skill(game: &mut Game, skill_id: i32, source_id: i32, target: Option<i32>) -> bool {
    let targets: Vec<i32> = match target {
        Some(actor_id) => vec![actor_id],
        None => game.party.actor_ids().collect(),
    };
    let mut was_used = false;
    for actor_id in targets {
        was_used |= actors::use_skill(game, actor_id, skill_id, source_id);
    }
    if was_used {
        let env = &game.env;
        if let Some(source) = game.actors.get_mut(source_id) {
            let sp = source.calculate_skill_cost(env, skill_id);
            source.set_sp(env, source.sp().wrapping_sub(sp));
            let hp = source.calculate_skill_hp_cost(env, skill_id);
            source.set_hp(env, source.hp().wrapping_sub(hp));
        }
    }
    was_used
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
    on_party_changed(game, actor_id, true);
}

pub fn remove_actor(game: &mut Game, actor_id: i32) {
    let party = &mut game.party.data.party;
    let Some(index) = party.iter().position(|id| i32::from(*id) == actor_id) else {
        return;
    };
    party.remove(index);
    player::reset_graphic(game);
    if game.actors.get(actor_id).is_some() {
        on_party_changed(game, actor_id, false);
    }
}

/// `OnPartyChanged` of a battle, also with another scene above it. Only the one of 2003 does
/// something.
fn on_party_changed(game: &mut Game, actor_id: i32, added: bool) {
    if game.scenes.contains(SceneKind::Battle) && !game.battle.is_scene_of_2000 {
        scene_battle_2k3::on_party_changed(game, actor_id, added);
    }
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

/// `GetFatigue`: how worn out the party is, from 0 to 100. A third of it is the SP.
pub fn fatigue(game: &Game) -> i32 {
    let mut members = (game.party.actor_ids())
        .filter_map(|id| game.actors.get(id))
        .peekable();
    if members.peek().is_none() {
        return 0;
    }
    let (mut hp, mut total_hp, mut sp, mut total_sp) = (0i32, 0i32, 0i32, 0i32);
    for actor in members {
        hp = hp.wrapping_add(actor.hp());
        total_hp = total_hp.wrapping_add(actor.max_hp(&game.env));
        sp = sp.wrapping_add(actor.sp());
        total_sp = total_sp.wrapping_add(actor.max_sp(&game.env));
    }
    if total_sp == 0 {
        total_sp = 1;
    }
    let part =
        (f64::from(hp) / f64::from(total_hp) * 2.0 + f64::from(sp) / f64::from(total_sp)) / 3.0;
    // `lrint`
    100i32.wrapping_sub((100.0 * part).round_ties_even() as i32)
}

pub fn inc_steps(game: &mut Game) {
    let steps = &mut game.party.data.steps;
    *steps = steps.wrapping_add(1);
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

/// `SetupFromSave`. The actors are there already. The three lists of the items have the same
/// length afterwards and are sorted.
pub fn setup_from_save(game: &mut Game, save: SaveInventory) {
    let Game {
        party, actors, env, ..
    } = game;
    party.data = save;
    let data = &mut party.data;
    let (ids, counts) = (&mut data.item_ids, &mut data.item_counts);
    let usage = &mut data.item_usage;
    if counts.len() != ids.len() || usage.len() != ids.len() {
        output::debug(format_args!(
            "Save has inconsistent inventory! (ids={} counts={} usage={})",
            ids.len(),
            counts.len(),
            usage.len()
        ));
        // Items without a count are left out below
        usage.resize(ids.len(), 0);
    }

    data.party.retain(|id| {
        let exists = actors.get(i32::from(*id)).is_some();
        if !exists {
            output::debug(format_args!("Removing invalid party member {id}"));
        }
        exists
    });

    let mut items: Vec<_> = (ids.iter().zip(&*counts).zip(&*usage))
        .map(|((id, count), usage)| (*id, *count, *usage))
        .collect();
    items.retain(|(id, ..)| {
        let exists = lcf::element(&env.db.items, i32::from(*id)).is_some();
        if !exists {
            output::debug(format_args!("Removing invalid item {id} from party"));
        }
        exists
    });
    // Old versions of EasyRPG did not sort them
    if !items.is_sorted_by_key(|(id, ..)| *id) {
        output::debug(format_args!(
            "Loaded Save Game with unsorted inventory! Sorting ..."
        ));
        items.sort_by_key(|(id, ..)| *id);
    }
    *ids = items.iter().map(|item| item.0).collect();
    *counts = items.iter().map(|item| item.1).collect();
    *usage = items.iter().map(|item| item.2).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing;

    #[test]
    fn fatigue_is_two_thirds_of_the_hit_points_and_one_of_the_sp() {
        let mut database = testing::database();
        database.actors = vec![lcf::Actor {
            id: 1,
            ..Default::default()
        }];
        let mut game = testing::game_with(database, testing::map_with(Vec::new()));
        game.party.data.party.clear();
        assert_eq!(fatigue(&game), 0);
        game.party.data.party = vec![1];
        let env = &game.env;
        let actor = game.actors.get_mut(1).unwrap();
        let (max_hp, max_sp) = (actor.max_hp(env), actor.max_sp(env));
        actor.data.current_hp = max_hp;
        actor.data.current_sp = max_sp;
        // Without SP to have, the SP count as none
        assert_eq!(fatigue(&game), if max_sp == 0 { 33 } else { 0 });
        game.actors.get_mut(1).unwrap().data.current_hp = 0;
        game.actors.get_mut(1).unwrap().data.current_sp = 0;
        assert_eq!(fatigue(&game), 100);
    }
}
