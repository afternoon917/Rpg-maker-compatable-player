//! What a choice in the debug menu does: the `Do...` functions.

use super::SceneDebug;
use crate::engine::actors;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::interpreter::{self, EventType, ExecutionType};
use crate::engine::output;
use crate::engine::player::{TeleportTarget, TeleportType};
use crate::engine::scene::{self, SceneKind, SceneRequest};
use crate::engine::scene_battle::{self, BattleArgs};
use crate::engine::system::{self, Sfx};
use crate::engine::{command_list::CommandList, map};
use crate::lcf::{self, Troop};

/// `Game_Battle::GetActiveTroop`
pub(super) fn active_troop(game: &Game) -> Option<&Troop> {
    let troop = lcf::element(&game.env.db.troops, game.battle.troop_id);
    troop.filter(|_| game.is_battle_running())
}

/// The scene below goes on and the foreground event of the battle or of the map runs `what`.
fn run_in_foreground(game: &mut Game, what: impl FnOnce(&mut Game, InterpreterId)) -> &str {
    let (id, below, name) = if game.is_battle_running() {
        (InterpreterId::Battle, SceneKind::Battle, "battle")
    } else {
        (InterpreterId::Foreground, SceneKind::Map, "map")
    };
    what(game, id);
    scene::pop_until(game, below);
    name
}

pub(super) fn open_menu(game: &mut Game) {
    if game.scenes.contains(SceneKind::Menu) {
        scene::pop_until(game, SceneKind::Menu);
    } else {
        scene::replace(game, SceneRequest::Menu);
    }
}

impl SceneDebug {
    pub(super) fn do_switch(&mut self, game: &mut Game) {
        let id = self.value_below(0);
        if game.switches.is_valid(id) {
            game.switches.flip(id);
            game.map.set_need_refresh(true);
            self.refresh_detail(game);
        }
    }

    pub(super) fn do_variable(&mut self, game: &mut Game) {
        let (id, value) = (self.value_below(1), self.value_below(0));
        interpreter::set_variable_without_refresh(game, id, value);
        self.pop(game);
    }

    pub(super) fn do_gold(&mut self, game: &mut Game) {
        let delta = self.value_below(0).wrapping_sub(game.party.data.gold);
        game.party.gain_gold(&game.env, delta);
        self.pop(game);
    }

    pub(super) fn do_item(&mut self, game: &mut Game) {
        let id = self.value_below(1);
        let delta = self.value_below(0).wrapping_sub(game.party.item_count(id));
        game.party.add_item(&game.env, id, delta);
        game.map.set_need_refresh(true);
        self.pop(game);
    }

    pub(super) fn do_battle(&mut self, game: &mut Game) {
        let troop_id = self.value_below(0);
        if troop_id as i64 > game.env.db.troops.len() as i64 {
            return;
        }
        scene::pop_until(game, SceneKind::Map);
        if game.scenes.stack.is_empty() {
            return;
        }
        let mut args = BattleArgs {
            troop_id,
            ..Default::default()
        };
        output::debug(format_args!("Debug Scene starting battle {troop_id}."));
        map::setup_battle(game, &mut args);
        let request = scene_battle::create(game, args);
        scene::push(game, request);
    }

    pub(super) fn do_map(&mut self, game: &mut Game) {
        let [y, x, map_id] = [0, 1, 2].map(|n| self.value_below(n));
        scene::pop_until(game, SceneKind::Map);
        if !game.scenes.stack.is_empty() {
            game.player.reserve_teleport(TeleportTarget {
                map_id,
                x,
                y,
                direction: None,
                kind: TeleportType::Skill,
            });
        }
    }

    pub(super) fn do_full_heal(&mut self, game: &mut Game) {
        let entry = self.value_below(0);
        system::se_play_system(game, Sfx::UseItem);
        let party: Vec<i32> = game.party.actor_ids().collect();
        if entry <= 1 {
            for id in party {
                actors::full_heal(game, id);
            }
        } else if let Some(&id) = party.get(entry as usize - 2) {
            actors::full_heal(game, id);
        }
        self.list.update_list(game, 1);
        self.list.refresh(game);
    }

    pub(super) fn do_level(&mut self, game: &mut Game) {
        let (entry, level) = (self.value_below(1), self.value_below(0));
        let at = usize::try_from(entry.wrapping_sub(1)).ok();
        let id = at.and_then(|at| game.party.actor_ids().nth(at));
        if let Some(id) = id
            && game
                .actors
                .get(id)
                .is_some_and(|actor| actor.level() != level)
        {
            actors::change_level(game, id, level, None);
        }
        self.pop(game);
    }

    pub(super) fn do_move_speed(&mut self, game: &mut Game) {
        game.player.data.base.move_speed = self.value_below(0).clamp(1, 7);
        self.pop(game);
    }

    pub(super) fn do_common_event(&mut self, game: &mut Game) {
        let id = self.value_below(0);
        let index = usize::try_from(id).ok().and_then(|id| id.checked_sub(1));
        let Some(index) = index.filter(|&index| index < game.map.common_events.len()) else {
            return;
        };
        let target = run_in_foreground(game, |game, at| {
            interpreter::push_common_event(game, at, index, ExecutionType::DebugCall);
        });
        output::debug(format_args!(
            "Debug Scene Forced execution of common event {id} on the {target} foreground \
             interpreter."
        ));
    }

    pub(super) fn do_map_event(&mut self, game: &mut Game) {
        if !game.scenes.contains(SceneKind::Map) {
            return;
        }
        let (event_id, page_id) = (self.value_below(1), self.value_below(0));
        let Some(index) = game.event_index(event_id) else {
            return;
        };
        let Some(page) = game.event(index).page(page_id) else {
            return;
        };
        let (commands, page_id) = (page.commands.clone(), page.data.id);
        let target = run_in_foreground(game, |game, at| {
            let source = (ExecutionType::DebugCall, EventType::MapEvent);
            interpreter::push(game, at, source, commands, event_id, page_id);
        });
        output::debug(format_args!(
            "Debug Scene Forced execution of map event {event_id} page {page_id} on the {target} \
             foreground interpreter."
        ));
    }

    pub(super) fn do_battle_event(&mut self, game: &mut Game) {
        let number = self.value_below(0);
        let Some(troop) = active_troop(game) else {
            return;
        };
        let Some(page) = lcf::element(&troop.pages, number) else {
            return;
        };
        let (troop_id, page_id) = (troop.id, page.id);
        let commands = CommandList::new(page.event_commands.clone());
        let source = (ExecutionType::DebugCall, EventType::BattleEvent);
        interpreter::push(game, InterpreterId::Battle, source, commands, 0, 0);
        scene::pop_until(game, SceneKind::Battle);
        output::debug(format_args!(
            "Debug Scene Forced execution of battle troop {troop_id} event page {page_id} on the \
             battle foreground interpreter."
        ));
    }
}
