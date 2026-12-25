//! What goes on in each state of the scene: `ProcessSceneAction...` of
//! `src/scene_battle_rpg2k.cpp`.
//!
//! Each of the functions has steps, which `base.substate` counts. The original gives them names
//! in each function, so here they are constants there.

use super::SceneBattle2k;
use super::action::{ActionReturn, Steps};
use super::ui;
use crate::engine::algorithm::Algorithm;
use crate::engine::battle::{self, BattleResult};
use crate::engine::battler;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::pending_message::PendingMessage;
use crate::engine::scene_battle::{
    self, BattleOption, Next, SceneAction, Spoils, State, is_message_visible, message_without_face,
};
use crate::engine::system::{self, Bgm, Sfx};
use crate::engine::{message, output, terms};
use crate::lcf::BattleCommand;
use SceneAction::{ContinueThisFrame, WaitTillNextFrame};

/// Frames for the ways of the windows with commands
const MOVE_TIME: i32 = scene_battle::OPTION_COMMAND_TIME;

/// The first step in each state, and the one after a victory or a defeat
const BEGIN: i32 = 0;
const END: i32 = 1;

impl SceneBattle2k {
    /// `ProcessSceneAction`: one step
    pub(super) fn process_scene_action(&mut self, game: &mut Game) -> SceneAction {
        match self.base.state {
            State::Start => self.process_start(game),
            State::SelectOption => self.process_options(game),
            State::SelectActor => {
                self.select_next_actor(game, false);
                ContinueThisFrame
            }
            State::AutoBattle => {
                self.select_next_actor(game, true);
                ContinueThisFrame
            }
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
        if let Some(actor) = self.base.follow(game, next) {
            self.action_selected(game, actor);
        }
    }

    /// `ProcessSceneActionStart`: who comes
    fn process_start(&mut self, game: &mut Game) -> SceneAction {
        const DISPLAY_MONSTERS: i32 = 1;
        const FIRST_STRIKE: i32 = 2;
        const CLEAR: i32 = 3;

        let db = game.env.db.clone();
        match self.base.substate {
            BEGIN => {
                self.show_only_messages();
                let names = scene_battle::enemy_names(game);
                for name in &names {
                    // Wraps the lines. Then they come back one after the other.
                    (self.message_window).push_with_subject(game, &db.terms.encounter, name);
                }
                self.result_messages = std::mem::take(&mut self.message_window.lines).into();
                self.message_window.clear();
                if !names.is_empty() {
                    self.set_wait(4, 4);
                }
                self.base.substate = DISPLAY_MONSTERS;
            }
            DISPLAY_MONSTERS if self.result_messages.is_empty() => {
                self.base.substate = FIRST_STRIKE;
            }
            DISPLAY_MONSTERS if self.message_window.is_page_filled() => {
                self.message_window.clear();
                self.set_wait(4, 4);
            }
            DISPLAY_MONSTERS => {
                if let Some(line) = self.result_messages.pop_front() {
                    self.message_window.push(game, &line);
                }
                if self.result_messages.is_empty() || self.message_window.is_page_filled() {
                    self.set_wait(30, 70);
                } else {
                    self.set_wait(8, 8);
                }
            }
            FIRST_STRIKE => {
                self.message_window.clear();
                if self.base.first_strike {
                    self.message_window.push(game, &db.terms.special_combat);
                    self.set_wait(30, 70);
                }
                self.base.substate = CLEAR;
            }
            CLEAR => {
                self.message_window.clear();
                self.base.set_state(State::SelectOption);
            }
            _ => {}
        }
        ContinueThisFrame
    }

    /// `ProcessSceneActionFightAutoEscape`
    fn process_options(&mut self, game: &mut Game) -> SceneAction {
        const CHECK_EVENTS: i32 = 1;
        const WAIT_INPUT: i32 = 3;

        if self.base.substate == BEGIN {
            self.show_only_messages();
            self.base.substate = CHECK_EVENTS;
        }
        if self.base.substate == CHECK_EVENTS {
            if !self.check_battle_end_and_schedule_events(game) {
                return ContinueThisFrame;
            }
            // Nobody to choose for
            if !battle::is_any_controllable(game) {
                self.base.set_state(State::SelectActor);
                return ContinueThisFrame;
            }
            self.show_options(game);
            self.base.substate = WAIT_INPUT;
            // The button that closed a message chooses nothing.
            game.input.reset_trigger_keys();
            return ContinueThisFrame;
        }
        if self.base.substate == WAIT_INPUT {
            self.base.options_window.window.active = true;
            if game.input.is_triggered(Button::Decision) && !is_message_visible(game) {
                self.option_selected(game);
            }
        }
        WaitTillNextFrame
    }

    fn show_options(&mut self, game: &Game) {
        self.base.options_window.window.visible = true;
        self.base.status_window.window.visible = true;
        self.base.set_status_cursor(-1);
        self.base.set_command_cursor(-1);
        self.base.command_window.window.visible = true;
        self.message_window.window.visible = false;
        self.base.status_window.refresh(game);

        if self.base.previous_state == State::SelectCommand {
            self.move_command_windows(game, game.env.menu_offset.0, MOVE_TIME);
        } else {
            self.set_command_windows_x(game);
        }
    }

    fn option_selected(&mut self, game: &mut Game) {
        let index = usize::try_from(self.base.options_window.list.index).ok();
        let option = index.and_then(|index| self.base.battle_options.get(index));
        match option {
            Some(BattleOption::Battle) => {
                system::se_play_system(game, Sfx::Decision);
                self.refresh_target_window(game);
                self.base.target_window.window.visible = false;
                self.base.set_state(State::SelectActor);
            }
            Some(BattleOption::AutoBattle) => {
                self.base.set_state(State::AutoBattle);
                system::se_play_system(game, Sfx::Decision);
            }
            Some(BattleOption::Escape) => {
                if game.battle.allow_escape {
                    system::se_play_system(game, Sfx::Decision);
                    self.base.set_state(State::Escape);
                } else {
                    system::se_play_system(game, Sfx::Buzzer);
                }
            }
            Some(BattleOption::Win) => {
                scene_battle::kill_all_enemies(game);
                self.base.set_state(State::Victory);
            }
            Some(BattleOption::Lose) => self.base.set_state(State::Defeat),
            Some(BattleOption::Unknown) | None => {}
        }
    }

    /// `ProcessSceneActionCommand`
    fn process_command(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.base.substate == BEGIN {
            self.refresh_command_window(game);
            self.reset_windows(true);
            self.base.options_window.window.visible = true;
            self.base.status_window.window.visible = true;
            self.base.command_window.window.visible = true;
            if self.base.previous_state == State::SelectActor {
                self.base.set_command_cursor(0);
            }
            let x = game.env.menu_offset.0 - self.base.options_window.window.width;
            self.move_command_windows(game, x, MOVE_TIME);
            self.base.substate = WAIT_INPUT;
            return ContinueThisFrame;
        }
        if self.base.substate == WAIT_INPUT {
            self.base.command_window.window.active = true;
            if game.input.is_triggered(Button::Decision) {
                self.command_selected(game);
            } else if game.input.is_triggered(Button::Cancel) {
                system::se_play_system(game, Sfx::Cancel);
                self.actor_index = self.actor_index.saturating_sub(1);
                self.select_previous_actor(game);
            }
        }
        WaitTillNextFrame
    }

    fn command_selected(&mut self, game: &mut Game) {
        let index = self.base.command_window.list.index;
        if ui::has_own_commands(&game.env) {
            self.own_command_selected(game, index);
            return;
        }
        match index {
            0 => {
                let next = self.base.attack_selected(game);
                self.follow(game, next);
            }
            1 => {
                system::se_play_system(game, Sfx::Decision);
                self.base.set_state(State::SelectSkill);
            }
            2 => {
                let next = self.base.defend_selected(game);
                self.follow(game, next);
            }
            3 => {
                system::se_play_system(game, Sfx::Decision);
                self.base.set_state(State::SelectItem);
            }
            _ => {}
        }
    }

    /// A command of 2003. The index counts also the flight and the holes, which the window does
    /// not show.
    fn own_command_selected(&mut self, game: &mut Game, index: i32) {
        let (Some(actor_id), Some(actor)) = (self.base.active_actor, self.base.active_battler())
        else {
            return;
        };
        let command = scene_battle::command_at(game, actor_id, index);
        let Some((id, kind)) = command.map(|command| (command.id, command.r#type)) else {
            return;
        };
        game.battler_data_mut(actor).last_battle_action = id;
        match kind {
            BattleCommand::TYPE_ATTACK => {
                let next = self.base.attack_selected(game);
                self.follow(game, next);
            }
            BattleCommand::TYPE_DEFENSE => {
                let next = self.base.defend_selected(game);
                self.follow(game, next);
            }
            BattleCommand::TYPE_ITEM => {
                system::se_play_system(game, Sfx::Decision);
                self.base.set_state(State::SelectItem);
            }
            BattleCommand::TYPE_SKILL => {
                system::se_play_system(game, Sfx::Decision);
                self.base.skill_subset = 0;
                self.base.set_state(State::SelectSkill);
            }
            BattleCommand::TYPE_SPECIAL => {
                system::se_play_system(game, Sfx::Decision);
                // `SpecialSelected2k3` plays it once more.
                system::se_play_system(game, Sfx::Decision);
                let next = self.base.choose(game, Algorithm::do_nothing);
                self.follow(game, next);
            }
            BattleCommand::TYPE_SUBSKILL => {
                system::se_play_system(game, Sfx::Decision);
                let commands = &game.env.db.battlecommands.commands;
                self.base.skill_subset = scene_battle::subskill_type(commands, id);
                self.base.set_state(State::SelectSkill);
            }
            _ => {}
        }
    }

    /// The button Cancel goes back to `state`.
    fn cancel_to(&mut self, game: &mut Game, state: State) {
        system::se_play_system(game, Sfx::Cancel);
        self.base.set_state(state);
    }

    /// `ProcessSceneActionItem`
    fn process_item(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.base.substate == BEGIN {
            self.reset_windows(true);
            self.base.open_items(game, self.base.active_actor);
            self.base.substate = WAIT_INPUT;
        }
        if game.input.is_triggered(Button::Decision) {
            let next = self.base.item_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            self.cancel_to(game, State::SelectCommand);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionSkill`
    fn process_skill(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        // `actor_index` is already that of the next one.
        let place = self.actor_index as i32 - 1;
        if self.base.substate == BEGIN {
            self.reset_windows(true);
            self.base.open_skills(game, self.base.active_actor, place);
            self.base.substate = WAIT_INPUT;
        }
        if game.input.is_triggered(Button::Decision) {
            self.base.save_skill_index(place);
            let next = self.base.skill_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            self.base.save_skill_index(place);
            self.cancel_to(game, State::SelectCommand);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionEnemyTarget`
    fn process_enemy_target(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.base.substate == BEGIN {
            self.select_target_flash_count = 0;
            self.reset_windows(false);
            self.base.target_window.window.visible = true;
            self.base.target_window.window.active = true;
            self.base.set_target_cursor(0);
            self.base.substate = WAIT_INPUT;
        }

        self.select_target_flash_count += 1;
        if self.select_target_flash_count == 60 {
            if let Some(enemy) = self.base.target_enemy(game) {
                scene_battle::selection_flash(game, enemy);
            }
            self.select_target_flash_count = 0;
        }

        if game.input.is_triggered(Button::Decision) {
            let next = self.base.enemy_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            self.cancel_to(game, self.base.previous_state);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionAllyTarget`
    fn process_ally_target(&mut self, game: &mut Game) -> SceneAction {
        const WAIT_INPUT: i32 = 1;

        if self.base.substate == BEGIN {
            self.reset_windows(false);
            self.base.status_window.window.active = true;
            self.base.status_window.window.visible = true;
            self.base.set_status_cursor(0);
            self.base.substate = WAIT_INPUT;
        }
        if game.input.is_triggered(Button::Decision) {
            let next = self.base.ally_selected(game);
            self.follow(game, next);
        } else if game.input.is_triggered(Button::Cancel) {
            self.cancel_to(game, self.base.previous_state);
        }
        WaitTillNextFrame
    }

    /// `ProcessSceneActionBattle`: all act, one after the other.
    fn process_battle(&mut self, game: &mut Game) -> SceneAction {
        const PRE_ACTION: i32 = 1;
        const BATTLE_ACTION: i32 = 2;
        const POST: i32 = 3;

        if self.base.substate == BEGIN {
            self.show_only_messages();
            self.base.substate = PRE_ACTION;
        }

        if self.base.substate == PRE_ACTION {
            // Those who have died or left do nothing any more.
            while let Some(battler) = self.base.battle_actions.front()
                && !battler::exists(game, *battler)
            {
                self.base.remove_current_action(game);
            }
            // Events come before each action and after the last one.
            if !self.check_battle_end_and_schedule_events(game) {
                return ContinueThisFrame;
            }
            let Some(battler) = self.base.battle_actions.front().copied() else {
                self.base.substate = POST;
                return ContinueThisFrame;
            };
            // States and missing SP can forbid it now.
            scene_battle::prepare_battle_action(game, battler);
            self.pending_battle_action = game.battler_data(battler).algorithm.clone();
            self.base.wait = 0;
            self.steps = Steps::default();
            self.base.substate = BATTLE_ACTION;
        }

        if self.base.substate == BATTLE_ACTION {
            if self.process_pending_action(game) == ActionReturn::Continue {
                return ContinueThisFrame;
            }
            self.pending_battle_action = None;
            self.base.remove_current_action(game);
            self.message_window.clear();
            self.base.substate = PRE_ACTION;
            return ContinueThisFrame;
        }

        if self.base.substate == POST {
            self.actor_index = 0;
            self.base.first_strike = false;
            self.base.set_state(State::SelectOption);
        }
        WaitTillNextFrame
    }

    /// The next step of the action that runs
    fn process_pending_action(&mut self, game: &mut Game) -> ActionReturn {
        let Some(mut action) = self.pending_battle_action.take() else {
            output::warning(format_args!("ProcessBattleAction: Invalid battle action"));
            output::warning(format_args!("Please report a bug!"));
            return ActionReturn::Finished;
        };
        let result = self.process_battle_action(game, &mut action);
        scene_battle::update_chosen_action(game, &action);
        self.pending_battle_action = Some(action);
        result
    }

    /// `ProcessSceneActionVictory`
    fn process_victory(&mut self, game: &mut Game) -> SceneAction {
        if self.base.substate != BEGIN {
            self.base.end_battle(game, BattleResult::Victory);
            return WaitTillNextFrame;
        }
        self.show_only_messages();
        self.message_window.clear();

        let spoils = Spoils::new(game);
        let mut message = message_without_face();
        message.word_wrapped = terms::has_placeholders(&game.env);
        for (index, mut line) in spoils.lines(game).into_iter().enumerate() {
            // A short wait after each thing that the party gets
            if index > 0 {
                line.extend([game.env.escape_char, '.']);
            }
            message.push_line(game, &line);
        }
        let music = game.system.system_bgm(&game.env, Bgm::Victory).clone();
        system::bgm_play(game, &music);
        message.push_page_end();
        spoils.take(game, &mut message);
        self.end_with(game, message)
    }

    /// `ProcessSceneActionDefeat`
    fn process_defeat(&mut self, game: &mut Game) -> SceneAction {
        if self.base.substate != BEGIN {
            self.base.end_battle(game, BattleResult::Defeat);
            return WaitTillNextFrame;
        }
        self.show_only_messages();
        self.message_window.clear();

        let data = &mut game.system.data;
        data.message_prevent_overlap = 0;
        data.message_position = 2;
        data.message_transparent = 0;
        let mut message = message_without_face();
        message.word_wrapped = terms::has_placeholders(&game.env);
        message.push_line(game, &game.env.db.terms.defeat);
        let music = game.system.system_bgm(&game.env, Bgm::GameOver).clone();
        system::bgm_play(game, &music);
        self.end_with(game, message)
    }

    /// The battle ends after this message.
    fn end_with(&mut self, game: &mut Game, message: PendingMessage) -> SceneAction {
        message::set_pending_message(game, message);
        self.base.substate = END;
        ContinueThisFrame
    }

    /// `ProcessSceneActionEscape`
    fn process_escape(&mut self, game: &mut Game) -> SceneAction {
        const SUCCESS: i32 = 1;
        const FAILURE: i32 = 2;

        match self.base.substate {
            BEGIN => {
                self.show_only_messages();
                self.message_window.clear();
                let db = game.env.db.clone();
                let (next, text) = match self.base.try_escape(game) {
                    true => (SUCCESS, &db.terms.escape_success),
                    false => (FAILURE, &db.terms.escape_failure),
                };
                self.message_window.push(game, text);
                self.set_wait(10, 60);
                self.base.substate = next;
            }
            SUCCESS => {
                system::se_play_system(game, Sfx::Escape);
                self.base.end_battle(game, BattleResult::Escape);
            }
            FAILURE => self.start_turn(game),
            _ => return WaitTillNextFrame,
        }
        ContinueThisFrame
    }
}
