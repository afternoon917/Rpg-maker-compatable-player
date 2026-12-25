//! What goes on in each state of the scene: `ProcessSceneAction...` of
//! `src/scene_battle_rpg2k3.cpp`.
//!
//! Each of the functions has steps, which `scene_action_substate` counts. The original gives them
//! names in each function, so here they are constants there.

use super::action::{ActionReturn, ActionState, MOVE_FRAMES};
use super::ui::{self, ALTERNATIVE, GAUGE, TRADITIONAL};
use super::{EventTrigger, SceneAction, SceneBattle2k3};
use super::{face_target, is_ready_to_act, party_actors};
use super::{is_atb_active, is_escape_allowed_from_command, is_escape_allowed_from_options};
use crate::engine::actors;
use crate::engine::algorithm::Algorithm;
use crate::engine::battle::{self, BattleResult};
use crate::engine::battler::{self, BattlerId, Side};
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::message;
use crate::engine::pending_message::PendingMessage;
use crate::engine::scene_battle::{self, BattleOption, Next, State};
use crate::engine::system::{self, Bgm, Sfx};
use crate::engine::terms;
use crate::engine::view::sprite_actor::{self, LoopState, state as pose};
use crate::engine::view::window_battlestatus::ChoiceMode;
use crate::lcf::{self, BattleCommand, SaveActor, Skill, System};
use SceneAction::{ContinueThisFrame, WaitTillNextFrame};

/// Frames for the ways of the windows with commands
const MOVE_TIME: i32 = scene_battle::OPTION_COMMAND_TIME;

/// The first step in each state
const BEGIN: i32 = 0;

impl SceneBattle2k3 {
    /// `ProcessSceneAction`: one step
    pub(super) fn process_scene_action(&mut self, game: &mut Game) -> SceneAction {
        // An event has removed the one for whom the player chooses, or it has died.
        let active = self.base.active_actor.map(BattlerId::Actor);
        if active.is_some_and(|actor| !battler::exists(game, actor)) {
            self.base.status_window.refresh(game);
            self.set_active_actor(game, -1);
            if self.base.state != State::Battle {
                self.return_to_main_battle_state(game);
            }
        }

        match self.base.state {
            State::Start => self.process_start(game),
            State::SelectOption => self.process_options(game),
            State::SelectActor => self.process_actor(game),
            State::AutoBattle => self.process_auto_battle(game),
            State::SelectCommand => self.process_command(game),
            State::SelectItem => self.process_item(game),
            State::SelectSkill => self.process_skill(game),
            State::SelectEnemyTarget => self.process_enemy_target(game),
            State::SelectAllyTarget => self.process_ally_target(game),
            State::Battle => self.process_battle(game),
            State::Victory => self.process_victory(game),
            State::Defeat => self.process_defeat(game),
            State::Escape => self.process_escape(game),
        }
    }

    /// Does what the player has chosen.
    fn follow(&mut self, game: &mut Game, next: Next) {
        match next {
            Next::Stay => {}
            Next::State(state) => self.set_state(game, state),
            Next::SelectAlly => {
                self.set_state(game, State::SelectAllyTarget);
                (self.base.status_window).set_choice_mode(game, ChoiceMode::All);
            }
            Next::ActionSelected => {
                if let Some(actor_id) = self.base.active_actor {
                    self.action_selected(game, BattlerId::Actor(actor_id));
                }
            }
        }
    }

    /// `ProcessSceneActionStart`
    fn process_start(&mut self, game: &mut Game) -> SceneAction {
        const START_MESSAGE: i32 = 0;
        const SPECIAL_MESSAGE: i32 = 1;
        const UPDATE_BATTLERS: i32 = 2;
        const UPDATE_EVENTS: i32 = 3;

        let db = game.env.db.clone();
        let terms = &db.terms;
        match self.scene_action_substate {
            START_MESSAGE => {
                self.reset_windows(true);
                if !terms.battle_start.is_empty() {
                    self.show_notification(game, &terms.battle_start);
                    self.set_wait(10, 80);
                }
                self.scene_action_substate = SPECIAL_MESSAGE;
            }
            SPECIAL_MESSAGE => {
                self.end_notification();
                let special = &terms.special_combat;
                let ambush = &terms.easyrpg_battle2k3_special_combat_back;
                let text = match game.battle.condition {
                    System::BATTLE_CONDITION_NONE if !self.first_strike => None,
                    System::BATTLE_CONDITION_NONE
                    | System::BATTLE_CONDITION_INITIATIVE
                    | System::BATTLE_CONDITION_SURROUND => Some(special.as_str()),
                    System::BATTLE_CONDITION_BACK | System::BATTLE_CONDITION_PINCERS => {
                        Some(ambush.as_str())
                    }
                    _ => Some(""),
                };
                // It also waits if only the other text is there.
                if let Some(text) = text
                    && !(special.is_empty() && ambush.is_empty())
                {
                    self.show_notification(game, text);
                    self.set_wait(30, 70);
                }
                self.scene_action_substate = UPDATE_BATTLERS;
            }
            UPDATE_BATTLERS => {
                self.end_notification();
                super::update_enemies_direction(game);
                super::update_actors_direction(game);
                self.scene_action_substate = UPDATE_EVENTS;
            }
            UPDATE_EVENTS => {
                if self.check_battle_end_and_schedule_events(game, EventTrigger::All, None) {
                    self.set_state(game, State::SelectOption);
                }
            }
            _ => return WaitTillNextFrame,
        }
        ContinueThisFrame
    }

    /// `ProcessSceneActionFightAutoEscape`
    fn process_options(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        match self.scene_action_substate {
            BEGIN => {
                self.reset_windows(true);
                self.set_target_cursor(-1);
                if let Some(state) = self.state_without_options(game) {
                    self.hide_options(game, 1);
                    self.set_state(game, state);
                    return ContinueThisFrame;
                }
                self.show_options(game);
                self.scene_action_substate = WAIT_INPUT;
                ContinueThisFrame
            }
            WAIT_INPUT => {
                let window = game.message.window.as_ref();
                let is_message_visible = window.is_some_and(|message| message.window.visible);
                if game.input.is_triggered(Button::Decision) && !is_message_visible {
                    self.option_selected(game);
                }
                WaitTillNextFrame
            }
            _ => WaitTillNextFrame,
        }
    }

    /// The state that begins without a choice, `None` if there is something to choose
    fn state_without_options(&self, game: &Game) -> Option<State> {
        let options = &self.base.battle_options;
        let is_there = |option| options.contains(&option);
        let has_other = [
            BattleOption::AutoBattle,
            BattleOption::Win,
            BattleOption::Lose,
        ]
        .into_iter()
        .any(is_there);
        if ui::battle_type(game) == TRADITIONAL
            || !(has_other || is_escape_allowed_from_options(game, self.first_strike))
        {
            Some(State::SelectActor)
        } else if options.len() == 1 && is_there(BattleOption::AutoBattle) {
            Some(State::AutoBattle)
        } else {
            None
        }
    }

    /// The window with the options goes to the left, out of the screen.
    fn hide_options(&mut self, game: &Game, frames: i32) {
        let x = game.env.menu_offset.0 - self.base.options_window.window.width;
        self.move_command_windows(game, x, frames);
    }

    fn show_options(&mut self, game: &Game) {
        let mut options = self.base.battle_options.iter();
        let escape = options.position(|option| *option == BattleOption::Escape);
        if let Some(index) = escape {
            let is_allowed = is_escape_allowed_from_options(game, self.first_strike);
            (self.base.options_window).set_enabled(game, index, is_allowed);
        }
        self.base.options_window.window.active = true;
        self.base.options_window.window.visible = true;
        self.base.status_window.window.visible = true;
        if ui::battle_type(game) != GAUGE {
            self.base.command_window.window.visible = true;
        }
        self.set_active_actor(game, -1);
        self.refresh_command_window(game, game.party.actor_id(0));
        self.base.status_window.refresh(game);
        self.set_command_cursor(-1);

        if self.base.previous_state != State::Start {
            self.move_command_windows(game, game.env.menu_offset.0, MOVE_TIME);
        }
    }

    fn option_selected(&mut self, game: &mut Game) {
        let index = usize::try_from(self.base.options_window.list.index).ok();
        let option = index.and_then(|index| self.base.battle_options.get(index));
        match option {
            Some(BattleOption::Battle) => {
                system::se_play_system(game, Sfx::Decision);
                self.hide_options(game, MOVE_TIME);
                self.set_state(game, State::SelectActor);
            }
            Some(BattleOption::AutoBattle) => {
                self.hide_options(game, MOVE_TIME);
                self.set_state(game, State::AutoBattle);
                system::se_play_system(game, Sfx::Decision);
            }
            Some(BattleOption::Escape) => {
                if is_escape_allowed_from_options(game, self.first_strike) {
                    system::se_play_system(game, Sfx::Decision);
                    self.set_state(game, State::Escape);
                } else {
                    system::se_play_system(game, Sfx::Buzzer);
                }
            }
            Some(BattleOption::Win) => {
                for enemy in battle::battlers(game, Side::Enemies) {
                    // `Kill`
                    let hp = game.battler(enemy).hp();
                    let (mut battler, env) = game.battler_mut(enemy);
                    battler.change_hp(env, hp.wrapping_neg(), true);
                }
                self.set_state(game, State::Victory);
            }
            Some(BattleOption::Lose) => self.set_state(game, State::Defeat),
            Some(BattleOption::Unknown) | None => {}
        }
    }

    /// The button Cancel: back to the options
    fn cancel_to_options(&mut self, game: &mut Game) {
        self.set_active_actor(game, -1);
        system::se_play_system(game, Sfx::Cancel);
        self.set_state(game, State::SelectOption);
    }

    /// `ProcessSceneActionActor`
    fn process_actor(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;
        const WAIT_ACTOR: i32 = 2;

        let battle_type = ui::battle_type(game);
        if self.scene_action_substate == BEGIN {
            self.reset_windows(true);
            self.set_target_cursor(-1);
            self.base.status_window.window.visible = true;
            self.set_command_cursor(-1);

            if battle_type == TRADITIONAL {
                self.base
                    .status_window
                    .set_choice_mode(game, ChoiceMode::None);
                self.base.target_window.window.visible = true;
                self.scene_action_substate = WAIT_ACTOR;
                return ContinueThisFrame;
            }
            self.base
                .status_window
                .set_choice_mode(game, ChoiceMode::Ready);
            if battle_type == ALTERNATIVE {
                self.base.command_window.window.visible = true;
            }
            if game.env.db.battlecommands.easyrpg_sequential_order {
                self.scene_action_substate = WAIT_ACTOR;
                return ContinueThisFrame;
            }
            self.scene_action_substate = WAIT_INPUT;
        }

        match self.scene_action_substate {
            WAIT_INPUT => {
                self.update_ready_actors(game);
                self.follow_status_cursor(game);
                let is_active = self.base.active_actor.is_some();
                self.base.status_window.window.active = is_active;
                if battle_type != ALTERNATIVE {
                    self.base.command_window.window.visible = is_active;
                }
            }
            WAIT_ACTOR if battle_type == TRADITIONAL => {
                self.update_ready_actors(game);
                self.set_active_actor(game, self.next_ready_actor(game));
            }
            _ => {}
        }

        // Somebody waits to act: that comes first.
        if !self.base.battle_actions.is_empty() {
            self.set_state(game, State::Battle);
            return ContinueThisFrame;
        }

        match self.scene_action_substate {
            WAIT_INPUT => {
                let status = &self.base.status_window;
                if game.input.is_triggered(Button::Cancel) {
                    self.cancel_to_options(game);
                } else if status.window.active
                    && status.list.index >= 0
                    && game.input.is_triggered(Button::Decision)
                {
                    self.set_command_cursor(0);
                    self.set_state(game, State::SelectCommand);
                }
            }
            WAIT_ACTOR => {
                let index = self.next_ready_actor(game);
                self.set_active_actor(game, index);
                if index >= 0 {
                    self.set_command_cursor(0);
                    self.set_state(game, State::SelectCommand);
                } else if battle_type != TRADITIONAL && game.input.is_triggered(Button::Cancel) {
                    self.cancel_to_options(game);
                }
            }
            _ => {}
        }
        WaitTillNextFrame
    }

    /// The actor under the cursor becomes the active one. If it cannot act any more, the cursor
    /// goes to the next one that can.
    fn follow_status_cursor(&mut self, game: &Game) {
        let index = self.base.status_window.list.index;
        let selected = usize::try_from(index).ok();
        let selected = selected.and_then(|index| game.party.actor_id(index));
        if !selected.is_some_and(|actor_id| is_ready_to_act(game, actor_id)) {
            let next = self.next_ready_actor(game);
            if next != index {
                self.set_active_actor(game, next);
            }
        } else if selected != self.base.active_actor {
            self.set_active_actor(game, index);
        }
    }

    /// `ProcessSceneActionAutoBattle`
    fn process_auto_battle(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.scene_action_substate == BEGIN {
            self.reset_windows(true);
            self.set_target_cursor(-1);
            self.base.status_window.window.visible = true;
            self.set_command_cursor(-1);
            self.base
                .status_window
                .set_choice_mode(game, ChoiceMode::None);
            if ui::battle_type(game) == ALTERNATIVE {
                self.base.command_window.window.visible = true;
            }
            self.set_active_actor(game, -1);
            self.scene_action_substate = WAIT_INPUT;
        }
        if !self.base.battle_actions.is_empty() {
            self.set_state(game, State::Battle);
            return ContinueThisFrame;
        }
        if game.input.is_triggered(Button::Cancel) {
            self.cancel_to_options(game);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionCommand`
    fn process_command(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        let is_traditional = ui::battle_type(game) == TRADITIONAL;
        if self.scene_action_substate == BEGIN {
            self.reset_windows(true);
            self.set_target_cursor(-1);
            self.base.status_window.window.visible = true;
            self.base.command_window.window.visible = true;
            if is_traditional {
                self.base.target_window.window.visible = true;
            }
            self.base.command_window.window.active = true;
            self.scene_action_substate = WAIT_INPUT;
        }
        if is_atb_active(game) && !self.base.battle_actions.is_empty() {
            self.set_state(game, State::Battle);
            return ContinueThisFrame;
        }

        if game.input.is_triggered(Button::Decision) {
            let list = &self.base.command_window.list;
            // The change of the row is always the last one.
            if ui::has_row_command(game) && list.index >= list.row_max() - 1 {
                self.set_last_battle_action(game, -1);
                self.row_selected(game);
            } else {
                self.command_selected(game, list.index);
            }
        } else if !is_traditional && game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            self.set_state(game, State::SelectOption);
        }
        WaitTillNextFrame
    }

    fn set_last_battle_action(&self, game: &mut Game, command_id: i32) {
        if let Some(actor_id) = self.base.active_actor {
            game.battler_data_mut(BattlerId::Actor(actor_id))
                .last_battle_action = command_id;
        }
    }

    fn command_selected(&mut self, game: &mut Game, index: i32) {
        let Some(actor_id) = self.base.active_actor else {
            return;
        };
        let command = ui::command_at(game, actor_id, index);
        let Some((id, kind)) = command.map(|command| (command.id, command.r#type)) else {
            return;
        };
        self.set_last_battle_action(game, id);
        match kind {
            BattleCommand::TYPE_ATTACK => {
                // RPG_RT also wants a target for a weapon that hits all enemies.
                system::se_play_system(game, Sfx::Decision);
                self.set_state(game, State::SelectEnemyTarget);
            }
            BattleCommand::TYPE_DEFENSE => {
                let next = self.base.defend_selected(game);
                self.follow(game, next);
            }
            BattleCommand::TYPE_ESCAPE => self.escape_selected(game),
            BattleCommand::TYPE_ITEM => {
                system::se_play_system(game, Sfx::Decision);
                self.set_state(game, State::SelectItem);
            }
            BattleCommand::TYPE_SKILL => {
                system::se_play_system(game, Sfx::Decision);
                self.base.skill_subset = 0;
                self.recreate_sp_window(game);
                self.set_state(game, State::SelectSkill);
            }
            BattleCommand::TYPE_SPECIAL => {
                system::se_play_system(game, Sfx::Decision);
                // `SpecialSelected` plays it once more.
                system::se_play_system(game, Sfx::Decision);
                let next = self.base.choose(game, Algorithm::do_nothing);
                self.follow(game, next);
            }
            BattleCommand::TYPE_SUBSKILL => {
                system::se_play_system(game, Sfx::Decision);
                self.base.skill_subset = subskill_type(&game.env.db.battlecommands.commands, id);
                self.set_state(game, State::SelectSkill);
                self.recreate_sp_window(game);
            }
            _ => {}
        }
    }

    /// `EscapeSelected`
    fn escape_selected(&mut self, game: &mut Game) {
        if !is_escape_allowed_from_command(game) {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        system::se_play_system(game, Sfx::Decision);
        let next = self.base.choose(game, Algorithm::escape);
        self.follow(game, next);
    }

    /// `RowSelected`: the last one in front stays there. In front is the other row for an actor
    /// who looks to the other side.
    fn row_selected(&mut self, game: &mut Game) {
        let Some(actor_id) = self.base.active_actor else {
            return;
        };
        let is_in_front = |actor_id: &i32| {
            let is_flipped = game
                .battler(BattlerId::Actor(*actor_id))
                .is_direction_flipped();
            let actor = game.actors.get(*actor_id);
            actor.is_some_and(|actor| actor.data.row == i32::from(is_flipped))
        };
        if is_in_front(&actor_id)
            && party_actors(game)
                .iter()
                .filter(|id| is_in_front(id))
                .count()
                < 2
        {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        if let Some(actor) = game.actors.get_mut(actor_id) {
            actor.data.row = match actor.data.row {
                SaveActor::ROW_TYPE_FRONT => SaveActor::ROW_TYPE_BACK,
                _ => SaveActor::ROW_TYPE_FRONT,
            };
        }
        let id = BattlerId::Actor(actor_id);
        let position = battle::calculate_2k3_battle_position(game, id);
        game.battler_data_mut(id).position = position;
        let next = self.base.choose(game, Algorithm::do_nothing);
        self.follow(game, next);
    }

    /// `ProcessSceneActionItem`
    fn process_item(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.scene_action_substate == BEGIN {
            self.reset_windows(true);
            self.base.item_window.window.visible = true;
            self.base.item_window.window.active = true;
            self.base.help_window.window.visible = true;
            if let Some(actor_id) = self.base.active_actor {
                self.base.show_items(game, actor_id);
            }
            if ui::battle_type(game) == GAUGE {
                self.base.status_window.window.visible = true;
            }
            self.scene_action_substate = WAIT_INPUT;
        }
        if game.input.is_triggered(Button::Decision) {
            let next = self.base.item_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            self.set_state(game, State::SelectCommand);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionSkill`
    fn process_skill(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        let actor = self.base.active_actor.map(BattlerId::Actor);
        let place = actor.map_or(-1, |actor| battler::party_index(game, actor));
        if self.scene_action_substate == BEGIN {
            self.reset_windows(true);
            self.base.skill_window.window.active = true;
            if let Some(actor_id) = self.base.active_actor {
                self.base.show_skills(game, actor_id);
            }
            if self.base.previous_state == State::SelectCommand {
                self.base.restore_skill_index(place);
            }
            self.base.skill_window.window.visible = true;
            self.base.help_window.window.visible = true;
            // `SetHelpWindow`
            let skills = &mut self.base.skill_window;
            skills.list.request_help(&skills.window);
            skills.update_help(game, &mut self.base.help_window);
            match ui::battle_type(game) {
                TRADITIONAL => self.sp_window.window.visible = true,
                GAUGE => self.base.status_window.window.visible = true,
                _ => {}
            }
            self.scene_action_substate = WAIT_INPUT;
        }
        self.base.save_skill_index(place);

        if game.input.is_triggered(Button::Decision) {
            let next = self.base.skill_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            self.set_state(game, State::SelectCommand);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionEnemyTarget`
    fn process_enemy_target(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.scene_action_substate == BEGIN {
            self.refresh_target_window(game);
            self.set_target_cursor(0);
            match ui::battle_type(game) {
                TRADITIONAL => {
                    self.reset_windows(false);
                    self.base.command_window.window.visible = false;
                    self.base.target_window.window.visible = true;
                }
                ALTERNATIVE => {
                    self.reset_windows(true);
                    self.base.status_window.window.visible = true;
                    self.base.command_window.window.visible = true;
                }
                GAUGE => {
                    self.reset_windows(true);
                    self.base.status_window.window.visible = true;
                }
                _ => {}
            }
            self.base.target_window.window.active = true;
            self.scene_action_substate = WAIT_INPUT;
        }
        if game.input.is_triggered(Button::Decision) {
            // Another one is active afterwards.
            let actor = self.base.active_actor;
            let enemy = self.base.target_enemy(game);
            let next = self.base.enemy_selected(game);
            self.follow(game, next);
            if let (Next::ActionSelected, Some(actor), Some(enemy)) = (next, actor, enemy) {
                face_target(game, actor, enemy);
            }
            self.set_target_cursor(-1);
        } else if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            self.set_state(game, self.base.previous_state);
            self.set_target_cursor(-1);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionAllyTarget`
    fn process_ally_target(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.scene_action_substate == BEGIN {
            let battle_type = ui::battle_type(game);
            if let TRADITIONAL | ALTERNATIVE | GAUGE = battle_type {
                self.reset_windows(battle_type != TRADITIONAL);
                self.base.status_window.window.visible = true;
            }
            if battle_type == ALTERNATIVE {
                self.base.command_window.window.visible = true;
                self.set_command_cursor(-1);
            }
            self.base.status_window.window.active = true;
            self.scene_action_substate = WAIT_INPUT;
        }
        if game.input.is_triggered(Button::Decision) {
            let next = self.base.ally_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            if let Some(actor_id) = self.base.active_actor {
                self.set_status_cursor(battler::party_index(game, BattlerId::Actor(actor_id)));
            }
            self.set_state(game, self.base.previous_state);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionBattle`: those who have chosen something act.
    fn process_battle(&mut self, game: &mut Game) -> SceneAction {
        const PRE_ACTION: i32 = 1;
        const BATTLE_ACTION: i32 = 2;
        const POST: i32 = 4;

        if self.scene_action_substate == BEGIN {
            self.reset_windows(false);
            self.scene_action_substate = PRE_ACTION;
        }

        if self.scene_action_substate == PRE_ACTION {
            let Some(battler) = self.base.battle_actions.front().copied() else {
                self.scene_action_substate = POST;
                return ContinueThisFrame;
            };
            // States and missing SP can forbid it now.
            scene_battle::prepare_battle_action(game, battler);
            self.pending_battle_action = game.battler_data(battler).algorithm.clone();
            self.battle_action_state = ActionState::Begin;
            self.next_turn(game, battler);
            self.scene_action_substate = BATTLE_ACTION;
        }

        if self.scene_action_substate == BATTLE_ACTION {
            let mut result = ActionReturn::Finished;
            if let Some(mut action) = self.pending_battle_action.take() {
                result = self.process_battle_action(game, &mut action);
                // In the original both are the same, so for example the targets that it has just
                // found are in both. But a state can have put another one in its place.
                if let Some(chosen) = &mut game.battler_data_mut(action.source).algorithm
                    && chosen.kind == action.kind
                {
                    chosen.clone_from(&action);
                }
                self.pending_battle_action = Some(action);
            }
            // An event or the action itself has ended it. The original forgets the pending action
            // here, but still uses it in the victory for an actor who has to go back.
            if self.base.state != State::Battle {
                self.base.remove_current_action(game);
            }
            match result {
                ActionReturn::Continue => return ContinueThisFrame,
                ActionReturn::Wait => return WaitTillNextFrame,
                ActionReturn::Finished => {}
            }
            self.pending_battle_action = None;
            self.base.remove_current_action(game);
            if !self.check_battle_end_conditions(game) {
                self.scene_action_substate = PRE_ACTION;
            }
            return ContinueThisFrame;
        }

        if self.scene_action_substate == POST {
            let active = self.base.active_actor.map(BattlerId::Actor);
            if active.is_some_and(|actor| battler::exists(game, actor)) {
                self.set_state(game, self.base.previous_state);
            } else {
                self.return_to_main_battle_state(game);
            }
        }
        WaitTillNextFrame
    }

    /// The windows after the battle
    fn show_end_windows(&mut self, game: &Game) {
        self.reset_windows(true);
        self.base.status_window.window.visible = true;
        match ui::battle_type(game) {
            TRADITIONAL => {
                self.base
                    .status_window
                    .set_choice_mode(game, ChoiceMode::None);
                self.base.target_window.window.visible = true;
            }
            ALTERNATIVE => self.base.command_window.window.visible = true,
            _ => {}
        }
        // Not frames: the original counts all of them in one frame.
        self.battle_end_timer = 60;
    }

    /// `ProcessSceneActionVictory`
    fn process_victory(&mut self, game: &mut Game) -> SceneAction {
        const CBA_INIT: i32 = 0;
        const CBA_MOVE: i32 = 1;
        const BEGIN: i32 = 2;
        const PRE_MESSAGE: i32 = 3;
        const MESSAGES: i32 = 4;
        const END: i32 = 5;

        match self.scene_action_substate {
            CBA_INIT => {
                self.end_attacks(game);
                let must_go_back = self.cba.mover.is_some() && self.cba.is_back;
                self.scene_action_substate = match self.pending_battle_action.take() {
                    Some(action) if must_go_back => {
                        self.cba_init(game, &action);
                        CBA_MOVE
                    }
                    _ => BEGIN,
                };
                return WaitTillNextFrame;
            }
            CBA_MOVE => {
                self.cba_move(game);
                if self.cba.move_frame >= MOVE_FRAMES {
                    self.scene_action_substate = BEGIN;
                }
                return WaitTillNextFrame;
            }
            BEGIN => {
                self.show_end_windows(game);
                self.scene_action_substate = PRE_MESSAGE;
            }
            _ => {}
        }

        match self.scene_action_substate {
            PRE_MESSAGE if self.battle_end_timer > 0 => self.battle_end_timer -= 1,
            PRE_MESSAGE => {
                for actor_id in actors_with_sprite(game) {
                    game.battler_data_mut(BattlerId::Actor(actor_id)).defending = false;
                    let repeat = LoopState::Loop;
                    sprite_actor::set_animation_state(game, actor_id, pose::VICTORY, repeat, 0);
                }
                let music = game.system.system_bgm(&game.env, Bgm::Victory).clone();
                system::bgm_play(game, &music);
                self.set_wait(30, 30);
                self.scene_action_substate = MESSAGES;
            }
            MESSAGES => {
                let message = take_spoils(game);
                show_end_message(game, message);
                self.base.status_window.refresh(game);
                self.scene_action_substate = END;
            }
            END => self.base.end_battle(game, BattleResult::Victory),
            _ => return WaitTillNextFrame,
        }
        ContinueThisFrame
    }

    /// The actors stop to attack. One of them can still be away from its place.
    fn end_attacks(&mut self, game: &mut Game) {
        for actor_id in actors_with_sprite(game) {
            if let Some(sprite) = sprite_actor::sprite_mut(game, actor_id) {
                sprite.set_normal_attacking(false);
                sprite.reset_fixed_facing_direction();
            }
            let view = game.view.battle.as_mut();
            if let Some(weapon) = view.and_then(|view| view.weapons.get_mut(&actor_id)) {
                weapon.stop_attack();
            }
        }
    }

    /// `ProcessSceneActionDefeat`
    fn process_defeat(&mut self, game: &mut Game) -> SceneAction {
        const PRE_MESSAGE: i32 = 1;
        const MESSAGES: i32 = 2;
        const END: i32 = 3;

        if self.scene_action_substate == BEGIN {
            self.show_end_windows(game);
            self.scene_action_substate = PRE_MESSAGE;
        }
        match self.scene_action_substate {
            PRE_MESSAGE if self.battle_end_timer > 0 => self.battle_end_timer -= 1,
            PRE_MESSAGE => {
                let music = game.system.system_bgm(&game.env, Bgm::GameOver).clone();
                system::bgm_play(game, &music);
                self.set_wait(60, 60);
                self.scene_action_substate = MESSAGES;
            }
            MESSAGES => {
                let data = &mut game.system.data;
                data.message_prevent_overlap = 0;
                data.message_position = 0;
                data.message_transparent = 0;
                let mut message = message_without_face();
                message.push_line(game, &game.env.db.terms.defeat);
                show_end_message(game, message);
                self.scene_action_substate = END;
            }
            END => self.base.end_battle(game, BattleResult::Defeat),
            _ => return WaitTillNextFrame,
        }
        ContinueThisFrame
    }

    /// `ProcessSceneActionEscape`
    fn process_escape(&mut self, game: &mut Game) -> SceneAction {
        const FAILURE: i32 = 1;
        const SUCCESS: i32 = 2;

        match self.scene_action_substate {
            BEGIN => {
                if self.base.previous_state == State::SelectOption || self.base.try_escape(game) {
                    // There is no text, but the wait for it.
                    system::se_play_system(game, Sfx::Escape);
                    for actor_id in party_actors(game) {
                        let repeat = LoopState::Loop;
                        let number = pose::WALKING_RIGHT;
                        sprite_actor::set_animation_state(game, actor_id, number, repeat, 0);
                    }
                    self.running_away = true;
                    self.scene_action_substate = SUCCESS;
                } else {
                    self.scene_action_substate = FAILURE;
                    let db = game.env.db.clone();
                    self.show_notification(game, &db.terms.escape_failure);
                }
                self.set_wait(10, 30);
            }
            FAILURE => {
                self.end_notification();
                self.return_to_main_battle_state(game);
            }
            SUCCESS => {
                self.end_notification();
                self.base.end_battle(game, BattleResult::Escape);
            }
            _ => return WaitTillNextFrame,
        }
        ContinueThisFrame
    }
}

/// `SubskillSelected`: the kind of skills of a command. The commands with a lower number that
/// also have their own kind come before it.
fn subskill_type(commands: &[BattleCommand], command_id: i32) -> i32 {
    let before = usize::try_from(command_id.saturating_sub(1)).unwrap_or(0);
    let others = commands.iter().take(before);
    let count = others.filter(|other| other.r#type == BattleCommand::TYPE_SUBSKILL);
    Skill::TYPE_SUBSKILL + count.count() as i32
}

/// The actors in the battle who can still do something and have a picture
fn actors_with_sprite(game: &Game) -> Vec<i32> {
    let mut actors = party_actors(game);
    actors.retain(|id| {
        battler::exists(game, BattlerId::Actor(*id)) && sprite_actor::sprite(game, *id).is_some()
    });
    actors
}

fn message_without_face() -> PendingMessage {
    PendingMessage {
        enable_face: false,
        ..Default::default()
    }
}

/// After a victory: experience, money and items. Takes random numbers for the items. Returns
/// what the player reads.
fn take_spoils(game: &mut Game) -> PendingMessage {
    let db = game.env.db.clone();
    let exp = battle::exp(game);
    let money = battle::money(game);
    let drops = battle::generate_drops(game);

    let mut lines = vec![format!("{}{}|", db.terms.victory, game.env.escape_char)];
    if exp > 0 {
        lines.push(terms::experience_gained_message(&game.env, exp));
    }
    if money > 0 {
        lines.push(terms::gold_received_message(&game.env, money));
    }
    for item_id in &drops {
        let item = lcf::element(&db.items, *item_id);
        lines.push(terms::item_received_message(&game.env, item));
    }
    let mut message = message_without_face();
    for line in lines {
        message.push_line(game, &line);
        message.push_page_end();
    }

    for actor_id in party_actors(game) {
        if battler::exists(game, BattlerId::Actor(actor_id)) {
            let old = game.actors.get(actor_id).map_or(0, |actor| actor.exp());
            actors::change_exp(game, actor_id, old.wrapping_add(exp), Some(&mut message));
        }
    }
    game.party.gain_gold(&game.env, money);
    for item_id in drops {
        game.party.add_item(&game.env, item_id, 1);
    }
    message
}

/// Each line of the message is a page of the window, which is only as high as one line.
fn show_end_message(game: &mut Game, mut message: PendingMessage) {
    if let Some(window) = &mut game.message.window {
        window.window.height = 32;
    }
    set_one_line_per_page(&mut message);
    message::set_pending_message(game, message);
}

/// `SetMaxLinesPerPage(1)`
fn set_one_line_per_page(message: &mut PendingMessage) {
    for line in &mut message.texts {
        if !line.ends_with('\x0C') {
            line.push('\x0C');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing;

    #[test]
    fn kinds_of_skills_are_counted_by_the_commands_for_them() {
        let kinds = [
            BattleCommand::TYPE_ATTACK,
            BattleCommand::TYPE_SUBSKILL,
            BattleCommand::TYPE_SKILL,
            BattleCommand::TYPE_SUBSKILL,
            BattleCommand::TYPE_SUBSKILL,
        ];
        let commands = kinds.map(|kind| BattleCommand {
            r#type: kind,
            ..Default::default()
        });
        let first = Skill::TYPE_SUBSKILL;
        for (id, kind) in [
            (2, first),
            (4, first + 1),
            (5, first + 2),
            (0, first),
            (i32::MIN, first),
        ] {
            assert_eq!(subskill_type(&commands, id), kind, "command {id}");
        }
    }

    #[test]
    fn each_line_after_a_battle_is_a_page() {
        let game = testing::game(vec![]);
        let mut message = message_without_face();
        message.push_line(&game, "Victory|");
        message.push_page_end();
        // A new level is more than one line
        message.push_line(&game, "One level");
        message.push_line(&game, "One skill");
        message.push_page_end();
        set_one_line_per_page(&mut message);
        let text = message.texts.concat();
        assert_eq!(text, "Victory|\x0COne level\x0COne skill\x0C");
    }
}
