//! Waiting for a key: `KeyInputState` of `src/game_interpreter.cpp`.

use super::command::Command;
use super::set_variable;
use crate::engine::env::Env;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::input::Button;
use crate::engine::message;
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
    /// `fromSave`
    pub(super) fn from_save(save: &SaveEventExecState, env: &Env) -> Self {
        let (is_rpg2k3, is_maniac) = (env.is_rpg2k3(), env.is_patch_maniac());
        let mut state = Self {
            wait: save.keyinput_wait,
            timed: save.keyinput_timed,
            variable: save.keyinput_variable.into(),
            time_variable: save.keyinput_time_variable,
            ..Default::default()
        };
        // The Maniac patch has the mouse in the second bit
        let mut set = |value: i32, key: Key, mouse: Option<Key>| {
            state.keys[key as usize] |= value & if is_maniac { 1 } else { -1 } != 0;
            if let Some(mouse) = mouse.filter(|_| is_rpg2k3 && is_maniac) {
                state.keys[mouse as usize] = value & 2 != 0;
            }
        };
        set(save.keyinput_decision, Key::Decision, Some(Key::MouseLeft));
        set(save.keyinput_cancel, Key::Cancel, Some(Key::MouseRight));
        let shift_2k3 = save.keyinput_2kleft_2k3shift;
        // The mouse counts also with all directions
        if is_rpg2k3 {
            set(save.keyinput_2k3down, Key::Down, Some(Key::MouseScrollDown));
            set(save.keyinput_2k3left, Key::Left, None);
            set(save.keyinput_2k3right, Key::Right, None);
            set(save.keyinput_2k3up, Key::Up, Some(Key::MouseScrollUp));
            set(shift_2k3, Key::Shift, Some(Key::MouseMiddle));
            set(save.keyinput_2kshift_2k3numbers, Key::Numbers, None);
            set(save.keyinput_2kdown_2k3operators, Key::Operators, None);
        } else {
            set(save.keyinput_2kdown_2k3operators, Key::Down, None);
            set(save.keyinput_2kleft_2k3shift, Key::Left, None);
            set(save.keyinput_2kright, Key::Right, None);
            set(save.keyinput_2kup, Key::Up, None);
            set(save.keyinput_2kshift_2k3numbers, Key::Shift, None);
        }
        if save.keyinput_all_directions {
            for key in [Key::Down, Key::Left, Key::Right, Key::Up] {
                state.keys[key as usize] = true;
            }
        }
        state
    }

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
            // From a game that was saved with the other engine
            (save.keyinput_2kright, save.keyinput_2kup) = (0, 0);
        } else {
            save.keyinput_2kdown_2k3operators = direction(Key::Down, None);
            save.keyinput_2kleft_2k3shift = direction(Key::Left, None);
            save.keyinput_2kright = direction(Key::Right, None);
            save.keyinput_2kup = direction(Key::Up, None);
            save.keyinput_2kshift_2k3numbers = key(Key::Shift, None);
            (save.keyinput_2k3down, save.keyinput_2k3left) = (0, 0);
            (save.keyinput_2k3right, save.keyinput_2k3up) = (0, 0);
        }
    }

    /// `CheckInput`: the number of the wanted key that is pressed, 0 if there is none. The
    /// mouse comes first, then the highest number.
    fn check_input(&self, game: &Game) -> i32 {
        let is_down = |button| match self.wait {
            true => game.input.is_triggered(button),
            false => game.input.is_pressed(button),
        };
        let one = |key, button, number| (self.has(key) && is_down(button)).then_some(number);
        // The buttons follow each other
        let several = |key, first: Button, count: usize, number: i32| {
            let buttons = &Button::ALL[first as usize..][..count];
            let down = buttons.iter().rposition(|button| is_down(*button))?;
            self.has(key).then_some(number + down as i32)
        };
        one(Key::MouseScrollDown, Button::ScrollDown, 1001)
            .or_else(|| one(Key::MouseScrollUp, Button::ScrollUp, 1004))
            .or_else(|| one(Key::MouseMiddle, Button::MouseMiddle, 1007))
            .or_else(|| one(Key::MouseRight, Button::MouseRight, 1006))
            .or_else(|| one(Key::MouseLeft, Button::MouseLeft, 1005))
            .or_else(|| several(Key::Operators, Button::Plus, 5, 20))
            .or_else(|| several(Key::Numbers, Button::N0, 10, 10))
            .or_else(|| one(Key::Shift, Button::Shift, 7))
            .or_else(|| one(Key::Cancel, Button::Cancel, 6))
            .or_else(|| one(Key::Decision, Button::Decision, 5))
            .or_else(|| one(Key::Up, Button::Up, 4))
            .or_else(|| one(Key::Right, Button::Right, 3))
            .or_else(|| one(Key::Left, Button::Left, 2))
            .or_else(|| one(Key::Down, Button::Down, 1))
            .unwrap_or(0)
    }
}

/// Reads the keys that a `Key input` command asks for. Their places depend on the version of
/// the engine and, for old commands in a newer engine, on the number of parameters.
fn wanted_keys(env: &Env, com: &Command, state: &mut KeyInputState) {
    let maniac = env.is_patch_maniac();
    let count = com.param_count();
    // The Maniac patch has the mouse in the second bit
    let bit = |index: usize| com.param(index) & if maniac { 1 } else { -1 } != 0;
    let any = |index: usize| com.param(index) != 0;
    let mut set = |key: Key, wanted: bool| state.keys[key as usize] = wanted;
    let all_directions = [Key::Down, Key::Left, Key::Right, Key::Up];

    set(Key::Decision, bit(3));
    set(Key::Cancel, bit(4));
    // Shift, down, left, right, up
    let single = [Key::Shift, Key::Down, Key::Left, Key::Right, Key::Up];
    if env.is_rpg2k() {
        if count < 6 || env.is_rpg2k_legacy() {
            all_directions.iter().for_each(|key| set(*key, any(2)));
        } else {
            (5..).zip(single).for_each(|(at, key)| set(key, any(at)));
        }
    } else if count == 10 && !env.is_rpg2k3_legacy() {
        // From a game of RPG Maker 2000
        (5..).zip(single).for_each(|(at, key)| set(key, any(at)));
    } else {
        if count < 10 || env.is_rpg2k3_legacy() {
            all_directions.iter().for_each(|key| set(*key, any(2)));
        }
        set(Key::Numbers, any(5));
        set(Key::Operators, any(6));
        if count > 10 && env.is_major_updated_version() {
            set(Key::Shift, bit(9));
            set(Key::Down, bit(10));
            set(Key::Left, any(11));
            set(Key::Right, any(12));
            set(Key::Up, bit(13));
        }
        state.time_variable = com.param(7);
        state.timed = any(8);
    }
    if maniac {
        for (at, key) in [
            (3, Key::MouseLeft),
            (4, Key::MouseRight),
            (9, Key::MouseMiddle),
            (10, Key::MouseScrollDown),
            (13, Key::MouseScrollUp),
        ] {
            state.keys[key as usize] = com.param(at) & 2 != 0;
        }
    }
}

/// `CommandKeyInputProc`
pub fn command_key_input_proc(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let variable = com.param(0);
    let wait = com.param(1) != 0;
    if wait {
        // It is 0 in every frame without the key
        set_variable(game, variable, 0);
        if message::is_message_active(game) {
            return false;
        }
    }

    let mut state = KeyInputState {
        wait,
        variable,
        ..Default::default()
    };
    wanted_keys(&game.env, com, &mut state);
    if wait {
        // A key that was pressed before does not count, and nobody else sees it in this frame
        game.input.reset_trigger_keys();
    } else {
        let key = state.check_input(game);
        set_variable(game, variable, key);
    }
    game.interpreter_mut(id).keyinput = state;
    true
}

/// The part of the interpreter loop that waits for the key. False while there is none.
pub(super) fn update(game: &mut Game, id: InterpreterId) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    let state = &game.interpreter(id).keyinput;
    let variable = state.variable;
    let key = state.check_input(game);
    set_variable(game, variable, key);

    // A patch can have changed it
    if game.variables.get(variable) == 0 {
        let keyinput = &mut game.interpreter_mut(id).keyinput;
        keyinput.wait_frames = keyinput.wait_frames.wrapping_add(1);
        return false;
    }
    let state = &game.interpreter(id).keyinput;
    if state.timed {
        set_variable(
            game,
            state.time_variable,
            state.wait_frames.wrapping_mul(10) / 60,
        );
    }
    game.interpreter_mut(id).keyinput.wait = false;
    true
}
