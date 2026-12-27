//! Opening and leaving the views of the debug menu: the `PushUi...` functions and `Pop`.

use super::{Level, Mode, SceneDebug, Ui};
use crate::engine::game::Game;
use crate::engine::scene;
use crate::engine::system::{self, Sfx};
use crate::engine::view::window_varlist::Mode as ListMode;

impl SceneDebug {
    pub(super) fn push(&mut self, ui: Ui) {
        self.top = (self.top + 1).min(self.stack.len() - 1);
        self.stack[self.top] = Level { ui, value: 0 };

        self.range.window.active = false;
        self.list.window.active = false;
        let others = [
            &mut self.interpreter.window,
            &mut self.number.window,
            &mut self.string_view.window,
        ];
        for window in others {
            window.active = false;
            window.visible = false;
        }
    }

    pub(super) fn push_range_list(&mut self, game: &mut Game) {
        self.push(Ui::RangeList);
        self.setup_range_list(game);
        self.range.window.active = true;
        self.update_range_window(game);
        self.refresh_detail(game);
        if self.mode == Mode::Interpreter {
            self.interpreter.window.visible = true;
        }
    }

    pub(super) fn push_var_list(&mut self, game: &mut Game) {
        let was_range_list = self.stack[self.top].ui == Ui::RangeList;
        self.push(Ui::VarList);
        let entry = game.debug_positions[self.mode as usize].entry;
        if !was_range_list {
            self.setup_range_list(game);
        }
        self.list.window.active = true;
        self.list.set_item_index(entry);
        self.update_range_window(game);
        self.list.refresh(game);
    }

    pub(super) fn push_number_input(
        &mut self,
        game: &mut Game,
        value: i32,
        digits: i32,
        signed: bool,
    ) {
        self.push(Ui::NumberInput);
        self.number.set_number(game, value);
        self.number.set_show_operator(signed);
        self.number.window.visible = true;
        self.number.window.active = true;
        self.number.set_max_digits(game, digits);
        self.refresh_detail(game);
        self.update_range_window(game);
    }

    pub(super) fn push_string_view(&mut self, game: &mut Game) {
        let id = self.value_below(0);
        let value = game.strings.get(id).to_owned();
        if value.is_empty() {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        self.push(Ui::StringView);
        self.list.window.active = false;
        let view = &mut self.string_view;
        view.window.active = true;
        view.window.visible = true;
        system::se_play_system(game, Sfx::Decision);
        view.set_text(&value, game.strings.is_parsed(id));
        view.list.set_index(&mut view.window, 0);
        view.refresh(game);
    }

    pub(super) fn push_picture_view(&mut self, game: &mut Game) {
        let id = self.value_below(0);
        let exists = game
            .pictures
            .get(id)
            .is_some_and(|picture| picture.exists());
        if id <= 0 || !exists {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        self.push(Ui::Picture);
        self.list.window.active = false;
        self.picture.window.visible = true;
        system::se_play_system(game, Sfx::Decision);
        self.picture.set_picture_id(game, id);
        self.picture.refresh(game);
    }

    pub(super) fn push_interpreter_view(&mut self, game: &mut Game) {
        let was_range_list = self.stack[self.top].ui == Ui::RangeList;
        if !self.interpreter.is_valid() {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        self.push(Ui::Interpreter);
        if !was_range_list {
            self.setup_range_list(game);
        }
        let interpreter = &mut self.interpreter;
        interpreter.window.visible = true;
        self.list.window.visible = false;
        interpreter.window.active = true;
        interpreter.list.set_index(&mut interpreter.window, 0);
        self.update_range_window(game);
        self.interpreter.refresh(game);
    }

    pub(super) fn pop(&mut self, game: &mut Game) {
        self.range.window.active = false;
        self.list.window.active = false;
        self.number.window.active = false;
        self.number.window.visible = false;
        self.choices.window.active = false;
        self.string_view.window.active = false;
        self.string_view.window.visible = false;
        self.interpreter.window.active = false;
        self.picture.window.visible = false;

        let interpreter = &mut self.interpreter;
        let list = &mut self.list;
        if self.mode == Mode::Interpreter {
            interpreter.list.set_index(&mut interpreter.window, -1);
            interpreter.window.visible = true;
            list.window.visible = false;
        } else {
            list.list.set_index(&mut list.window, -1);
            list.window.visible = true;
            interpreter.window.visible = false;
        }

        // The windows are drawn as they are now until the next scene is shown
        if self.top == 0 {
            scene::pop(game);
            return;
        }
        self.top -= 1;

        let Level { ui, value } = self.stack[self.top];
        match ui {
            Ui::Main => {
                self.list.set_mode(game, ListMode::None);
                self.interpreter.window.visible = false;
                let entry = self.mode as i32 - 1;
                self.range_index = entry % 10;
                self.range_page = entry / 10;
                self.range.window.active = true;
                self.set_range_index(self.range_index);
            }
            Ui::RangeList => {
                self.range.window.active = true;
                self.restore_range(value);
                self.set_range_index(self.range_index);
            }
            Ui::VarList => {
                self.list.window.active = true;
                let entry = value.wrapping_sub(1) % self.list.item_count();
                self.list.set_item_index(entry);
            }
            Ui::NumberInput => {
                self.number.set_number(game, value);
                self.number.window.active = true;
                self.number.window.visible = true;
            }
            // Nothing opens on top of these
            Ui::StringView | Ui::Interpreter | Ui::Picture => {}
        }

        if self.top == 0 {
            self.mode = Mode::Main;
        }
        self.update_range_window(game);
        self.refresh_detail(game);
    }
}
