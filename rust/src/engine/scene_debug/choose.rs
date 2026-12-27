//! The decision key: by the entry of the main menu and how deep the menu is, the next view or
//! the action.

use super::states::ParallelStates;
use super::{Mode, SceneDebug, actions};
use crate::engine::game::Game;
use crate::engine::party::Party;
use crate::engine::scene::{self, SceneKind, SceneRequest};
use crate::engine::view::window_varlist::{is_map, party_actor};

impl SceneDebug {
    /// The part of the decision key that depends on the entry and on how deep the menu is
    pub(super) fn choose(&mut self, game: &mut Game, depth: usize, value: i32) {
        match self.mode {
            Mode::Main => {}
            Mode::Save => {
                scene::pop_until(game, SceneKind::Map);
                scene::push(game, SceneRequest::Save);
            }
            Mode::Load => {
                scene::push(game, SceneRequest::Load);
                self.mode = Mode::Main;
            }
            Mode::Switch => match depth {
                3.. => self.do_switch(game),
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::Variable => match depth {
                4.. => self.do_variable(game),
                3 => {
                    if game.variables.is_valid(value) {
                        let old = game.variables.get(value);
                        let digits = game.variables.max_digits() as i32;
                        self.push_number_input(game, old, digits, true);
                    }
                }
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::Gold => {
                if depth > 1 {
                    self.do_gold(game);
                } else {
                    let gold = game.party.data.gold;
                    self.push_number_input(game, gold, 6, false);
                    self.range_index = 0;
                    self.set_range_index(0);
                }
            }
            Mode::Item => match depth {
                4.. => self.do_item(game),
                3 => self.ask_item_count(game, value),
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::Battle => match depth {
                3.. => self.do_battle(game),
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::Map => match depth {
                5.. => self.do_map(game),
                // The height that was typed last, if the player has come back
                4 => {
                    let y = *self.value_above(1);
                    self.push_number_input(game, y, 4, false);
                }
                3 => {
                    if is_map(game, value) {
                        *self.value_above(1) = 0;
                        *self.value_above(2) = 0;
                        self.push_number_input(game, 0, 4, false);
                    }
                }
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::FullHeal => {
                if depth > 1 {
                    self.do_full_heal(game);
                } else {
                    self.push_var_list(game);
                }
            }
            Mode::Level => match depth {
                3.. => self.do_level(game),
                2 => self.ask_level(game, value),
                _ => self.push_var_list(game),
            },
            Mode::MoveSpeed => {
                if depth > 1 {
                    self.do_move_speed(game);
                } else {
                    let speed = game.player.data.base.move_speed;
                    self.push_number_input(game, speed, 1, false);
                    self.range_index = 0;
                    self.set_range_index(0);
                }
            }
            Mode::CallCommonEvent => match depth {
                3.. => self.do_common_event(game),
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::CallMapEvent => match depth {
                4.. => self.do_map_event(game),
                3 => self.ask_page(game, value),
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::CallBattleEvent => {
                if depth > 1 {
                    self.do_battle_event(game);
                } else {
                    self.ask_battle_page(game);
                }
            }
            Mode::String => match depth {
                3 => self.push_string_view(game),
                2 => self.push_var_list(game),
                1 => self.push_range_list(game),
                _ => {}
            },
            Mode::PictureTool => match depth {
                3.. => self.push_picture_view(game),
                2 => self.push_var_list(game),
                _ => self.push_range_list(game),
            },
            Mode::Interpreter => match depth {
                2 => self.push_interpreter_view(game),
                1 => {
                    if self.states.is_none() {
                        self.states = Some(ParallelStates::of(game));
                    }
                    self.push_range_list(game);
                    self.interpreter.window.visible = true;
                    self.update_interpreter_window(game, self.selected_id());
                }
                _ => {}
            },
            Mode::OpenMenu => actions::open_menu(game),
        }
    }

    fn ask_item_count(&mut self, game: &mut Game, item_id: i32) {
        if item_id as i64 > game.env.db.items.len() as i64 {
            return;
        }
        let count = game.party.item_count(item_id);
        let most = Party::max_item_count(&game.env, item_id);
        let digits = if most >= 100 { 3 } else { 2 };
        self.push_number_input(game, count, digits, false);
    }

    fn ask_level(&mut self, game: &mut Game, entry: i32) {
        let Some(actor) = party_actor(game, entry.wrapping_sub(1)) else {
            return;
        };
        let (level, max) = (actor.level(), actor.max_level(&game.env));
        let digits = if max >= 100 { 3 } else { 2 };
        self.push_number_input(game, level, digits, false);
    }

    fn ask_page(&mut self, game: &mut Game, event_id: i32) {
        let Some(index) = game.event_index(event_id) else {
            return;
        };
        let pages = game.event(index).event.pages.len();
        self.push_number_input(game, 1, digits_of(pages), false);
    }

    fn ask_battle_page(&mut self, game: &mut Game) {
        let Some(troop) = actions::active_troop(game) else {
            return;
        };
        let pages = troop.pages.len();
        self.push_number_input(game, 0, digits_of(pages), false);
    }
}

/// The digits for the number of a page. 0 pages: the logarithm of 0 ends as one digit.
fn digits_of(pages: usize) -> i32 {
    pages.checked_ilog10().map_or(1, |log| log as i32 + 1)
}
