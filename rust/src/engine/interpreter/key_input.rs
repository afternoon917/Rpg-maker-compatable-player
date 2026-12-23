//! Waiting for a key: `KeyInputState` of `src/game_interpreter.cpp`.

use crate::engine::env::Env;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::variables::Op;
use crate::lcf::SaveEventExecState;

/// `KeyInputState::Keys`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Down,
    Left,
    Right,
    Up,
    Decision,
    Cancel,
    Shift,
    Numbers,
    Operators,
    // Maniac patch
    MouseLeft,
    MouseRight,
    MouseMiddle,
    MouseScrollUp,
    MouseScrollDown,
}

const KEY_COUNT: usize = Key::MouseScrollDown as usize + 1;

#[derive(Clone, Debug, Default)]
pub struct KeyInputState {
    pub wait: bool,
    pub timed: bool,
    pub keys: [bool; KEY_COUNT],
    pub variable: i32,
    pub time_variable: i32,
    pub wait_frames: i32,
}

impl KeyInputState {
    fn has(&self, key: Key) -> bool {
        self.keys[key as usize]
    }

    /// `toSave`
    pub(super) fn to_save(&self, save: &mut SaveEventExecState, env: &Env) {
        let (is_rpg2k3, is_maniac) = (env.is_rpg2k3(), env.is_patch_maniac());
        let key = |key: Key, mouse: Option<Key>| {
            let mouse = is_rpg2k3 && is_maniac && mouse.is_some_and(|mouse| self.has(mouse));
            i32::from(self.has(key)) | i32::from(mouse) << 1
        };
        save.keyinput_wait = self.wait;
        // One byte, as in the original
        save.keyinput_variable = (self.variable & 0xFF) as u8;
        save.keyinput_time_variable = self.time_variable;
        save.keyinput_timed = self.timed;
        save.keyinput_decision = key(Key::Decision, Some(Key::MouseLeft));
        save.keyinput_cancel = key(Key::Cancel, Some(Key::MouseRight));

        let all = [Key::Down, Key::Left, Key::Right, Key::Up]
            .iter()
            .all(|key| self.has(*key));
        save.keyinput_all_directions = all;
        let direction = |which: Key, mouse: Option<Key>| match all {
            true => key(which, mouse) & 2,
            false => key(which, mouse),
        };
        if is_rpg2k3 {
            save.keyinput_2k3down = direction(Key::Down, Some(Key::MouseScrollDown));
            save.keyinput_2k3left = direction(Key::Left, None);
            save.keyinput_2k3right = direction(Key::Right, None);
            save.keyinput_2k3up = direction(Key::Up, Some(Key::MouseScrollUp));
            save.keyinput_2kleft_2k3shift = key(Key::Shift, Some(Key::MouseMiddle));
            save.keyinput_2kshift_2k3numbers = key(Key::Numbers, None);
            save.keyinput_2kdown_2k3operators = key(Key::Operators, None);
        } else {
            save.keyinput_2kdown_2k3operators = direction(Key::Down, None);
            save.keyinput_2kleft_2k3shift = direction(Key::Left, None);
            save.keyinput_2kright = direction(Key::Right, None);
            save.keyinput_2kup = direction(Key::Up, None);
            save.keyinput_2kshift_2k3numbers = key(Key::Shift, None);
        }
    }

    /// `CheckInput`: the number of the wanted key that is pressed, 0 if there is none.
    fn check_input(&self, game: &Game) -> i32 {
        todo!("Interpreter and pictures: game_interpreter.cpp KeyInputState::CheckInput")
    }
}

/// The part of the interpreter loop that waits for the key. False while there is none.
pub(super) fn update(game: &mut Game, id: InterpreterId) -> bool {
    use super::on_variable_changed;
    if crate::engine::message::is_message_active(game) {
        return false;
    }
    let state = &game.interpreter(id).keyinput;
    let variable = state.variable;
    let key = state.check_input(game);
    game.variables.op(variable, Op::Set, key);
    game.map.set_need_refresh_for_var_change(variable);
    on_variable_changed(game, variable);

    // A patch can have changed it
    if game.variables.get(variable) == 0 {
        game.interpreter_mut(id).keyinput.wait_frames += 1;
        return false;
    }
    let state = &game.interpreter(id).keyinput;
    if state.timed {
        let (variable, time) = (state.time_variable, state.wait_frames * 10 / 60);
        game.variables.op(variable, Op::Set, time);
        game.map.set_need_refresh_for_var_change(variable);
        on_variable_changed(game, variable);
    }
    game.interpreter_mut(id).keyinput.wait = false;
    true
}
