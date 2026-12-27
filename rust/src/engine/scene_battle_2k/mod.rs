//! Battles of RPG Maker 2000: `src/scene_battle_rpg2k.cpp`. Also games of 2003 can have them.
//! Everybody chooses first, then all act one after the other, and a window tells what happens.
//! Here is what happens in each frame, and who acts when. `actions` has the choices of the player
//! and what else goes on, `ui` the windows, and `action` the steps of an action that runs.

mod action;
mod actions;
#[cfg(test)]
mod tests;
mod ui;

use std::cmp::Reverse;
use std::collections::VecDeque;

use super::algorithm::{Algorithm, Kind};
use super::battler::{BattlerId, Weapon};
use super::game::Game;
use super::interpreter::battle::schedule_next_page;
use super::scene::SceneKind;
use super::scene_battle::{self, Base, BattleArgs, SceneAction, State, is_event_running};
use super::scene_state::Scene;
use super::view::window::Window;
use super::view::window_battlemessage::WindowBattleMessage;
use super::view::{sprite_enemy, spriteset_battle};
use super::{battle, message, output};
use action::Steps;

pub struct SceneBattle2k {
    pub base: Base,
    /// `battle_message_window`
    message_window: WindowBattleMessage,
    /// `battle_result_messages` from `battle_result_messages_it` on: lines that are still to come
    result_messages: VecDeque<String>,
    /// The action that runs. It is out of here while a step of it runs.
    pending_battle_action: Option<Algorithm>,
    steps: Steps,
    /// Place in the party of the actor for whom the player chooses next
    actor_index: usize,
    select_target_flash_count: i32,
}

impl SceneBattle2k {
    /// `Start`. `None` if there is no such troop: then the battle is over at once.
    pub fn start(game: &mut Game, args: BattleArgs) -> Option<Self> {
        let algorithms = scene_battle::start(game, &args)?;
        let (base, message_window) = ui::create(game, &args, algorithms);
        let mut this = Self {
            base,
            message_window,
            result_messages: VecDeque::new(),
            pending_battle_action: None,
            steps: Steps::default(),
            actor_index: 0,
            select_target_flash_count: 0,
        };
        this.set_command_windows_x(game);
        this.show_only_messages();
        this.base.set_state(State::Start);
        // `CreateEnemySprites`
        for index in 0..game.battle.enemies.len() {
            sprite_enemy::add(game, index);
        }
        Some(this)
    }

    /// `UpdateBattleState`: false if nothing goes on in this frame.
    fn update_battle_state(&mut self, game: &mut Game) -> bool {
        if self.base.resumes_from_debug_scene() {
            return true;
        }
        scene_battle::update_screen(game);
        scene_battle::update_battlers(game);
        self.base.update_ui(game);
        self.message_window.update(game);
        self.base.update_events(game)
            && self.base.update_timers(game)
            && !self.base.is_debug_scene_called(game)
    }

    /// `CheckBattleEndAndScheduleEvents`: true if no event runs and the battle goes on.
    fn check_battle_end_and_schedule_events(&mut self, game: &mut Game) -> bool {
        if self.base.check_battle_end_conditions(game) {
            return false;
        }
        schedule_next_page(game, None, None);
        !is_event_running(game)
    }

    /// `SelectNextActor`: goes on until the player has to choose for somebody. After the last
    /// one the turn begins.
    fn select_next_actor(&mut self, game: &mut Game, auto_battle: bool) {
        while let Some(actor_id) = game.party.actor_id(self.actor_index) {
            self.base.active_actor = Some(actor_id);
            self.base.set_status_cursor(self.actor_index as i32);
            self.actor_index += 1;

            let id = BattlerId::Actor(actor_id);
            let actor = game.battler(id);
            let is_automatic = auto_battle
                || (game.actors.get(actor_id)).is_some_and(|actor| actor.data.auto_battle);
            if !actor.can_act(&game.env) {
                (game.battler_data_mut(id)).set_algorithm(Algorithm::none(id));
            } else if scene_battle::attack_by_state(game, id) {
                // Not at all enemies, whatever the weapon is
            } else if is_automatic {
                self.base.choose_actor_action(game, actor_id);
            } else {
                self.base.set_state(State::SelectCommand);
                return;
            }
            self.base.battle_actions.push_back(id);
        }
        self.start_turn(game);
    }

    /// The enemies choose too, and everybody acts.
    fn start_turn(&mut self, game: &mut Game) {
        self.base.set_state(State::Battle);
        // `NextTurn`
        battle::inc_turns(game);
        game.battle.interpreter.reset_pages_executed();

        self.create_enemy_actions(game);
        self.create_execution_order(game);
    }

    /// `SelectPreviousActor`: back to the last one for whom the player has chosen. The options
    /// come before the first one.
    fn select_previous_actor(&mut self, game: &mut Game) {
        loop {
            if self.base.active_actor == game.party.actor_id(0) {
                self.base.set_state(State::SelectOption);
                self.actor_index = 0;
                return;
            }
            self.actor_index = self.actor_index.saturating_sub(1);
            self.base.active_actor = game.party.actor_id(self.actor_index);
            if let Some(battler) = self.base.battle_actions.pop_back() {
                game.battler_data_mut(battler).algorithm = None;
            }
            let actor = self.base.active_actor.and_then(|id| game.actors.get(id));
            if actor.is_some_and(|actor| actor.is_controllable(&game.env)) {
                self.base.set_state(State::SelectActor);
                return;
            }
        }
    }

    /// `CreateExecutionOrder`: who is faster acts first, with some luck. Takes random numbers.
    fn create_execution_order(&mut self, game: &mut Game) {
        let actions = &mut self.base.battle_actions;
        for id in actions.iter().copied() {
            let battler = game.battler(id);
            let agility = battler.agi(&game.env, Weapon::All);
            let is_first = battler.has_preemptive_attack(&game.env, Weapon::All);
            let luck = game.rand.number(0, agility / 4 + 3);
            let data = game.battler_data_mut(id);
            data.battle_order = agility.wrapping_add(luck);
            let action = data.algorithm.as_ref();
            if is_first && action.is_some_and(|action| matches!(action.kind, Kind::Normal(_))) {
                // As in RPG_RT
                data.battle_order = data.battle_order.wrapping_add(9999);
            }
        }
        // Who is equally fast stays in the order of the choice. So it is in the original with up to
        // 16 battlers, for more it does not say.
        let actions = actions.make_contiguous();
        actions.sort_by_key(|id| Reverse(game.battler_data(*id).battle_order));

        let count = |id: &BattlerId| actions.iter().filter(|other| *other == id).count();
        if let Some(id) = actions.iter().find(|id| count(id) > 1) {
            let battler = game.battler(*id);
            output::warning(format_args!(
                "CreateExecutionOrder: Battler {} ({}) has multiple battle actions",
                battler.id(),
                battler.name(&game.env)
            ));
            output::warning(format_args!("Please report a bug!"));
        }
    }

    /// `CreateEnemyActions`: also for the dead
    fn create_enemy_actions(&mut self, game: &mut Game) {
        if self.base.first_strike {
            return;
        }
        for index in 0..game.battle.enemies.len() {
            let id = BattlerId::Enemy(index);
            if !game.battler(id).is_hidden() {
                self.base.choose_enemy_action(game, index);
                self.action_selected(game, id);
            }
        }
    }

    /// `ActionSelectedCallback`
    fn action_selected(&mut self, game: &mut Game, id: BattlerId) {
        self.base.action_selected(game, id);
        if !id.is_enemy() {
            self.base.set_state(State::SelectActor);
        }
    }

    /// `SetWait`
    fn set_wait(&mut self, min_wait: i32, max_wait: i32) {
        self.base.set_wait(min_wait, max_wait);
    }
}

impl Scene for SceneBattle2k {
    /// `vUpdate`
    fn update(&mut self, game: &mut Game) {
        let goes_on = self.update_battle_state(game);
        while goes_on
            // Something can have ended the battle or called another scene.
            && game.scenes.current() == SceneKind::Battle
            && !self.base.is_window_moving()
            && !message::is_message_active(game)
            && !is_event_running(game)
            && !self.base.process_sub_events(game)
            && self.base.check_wait(game)
            && self.process_scene_action(game) == SceneAction::ContinueThisFrame
        {}
        self.base.renew_options(game);
        spriteset_battle::update(game);
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let messages = || (index == ui::MESSAGE_WINDOW).then_some(&self.message_window.window);
        scene_battle::window(&self.base, index).or_else(messages)
    }

    fn continue_(&mut self, game: &mut Game, previous: SceneKind) {
        self.base.continue_(game, previous);
    }

    fn transition_in(&mut self, game: &mut Game, previous: SceneKind) {
        scene_battle::transition_in(game, previous);
    }

    fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
        scene_battle::transition_out(game, next);
    }
}
