//! Messages as events see them: `src/game_message.cpp`. The window is in `window_message`.
//!
//! The window belongs to the scene of the map or of the battle, which updates it. An
//! interpreter puts a [`PendingMessage`] into it and then waits until the window is free
//! again; the answer to a choice comes back through a [`ChoiceContinuation`].
//!
//! [`ChoiceContinuation`]: super::pending_message::ChoiceContinuation

use super::async_op::AsyncOp;
use super::game::Game;
use super::pending_message::PendingMessage;
use super::window_message::{self, WindowMessage};

/// Variables in variables: `easyrpg_default_max_recursion`
const MAX_RECURSION: i32 = 8;

#[derive(Default)]
pub struct Message {
    /// `None` until a map scene or a battle starts. Then every message is refused.
    pub window: Option<WindowMessage>,
    /// While there is a battle: that of the map, if there is one
    map_window: Option<Option<WindowMessage>>,
}

impl Message {
    /// `SetWindow` at the start of a battle, which has its own one
    pub fn enter_battle(&mut self, window: WindowMessage) {
        self.map_window = Some(self.window.replace(window));
    }

    /// The scene of the battle is gone. Does nothing without one.
    pub fn leave_battle(&mut self) {
        if let Some(window) = self.map_window.take() {
            self.window = window;
        }
    }

    /// The scene of the map is gone, or there was none (a battle test). A battle keeps its own
    /// window.
    pub fn leave_map(&mut self) {
        match &mut self.map_window {
            Some(window) => *window = None,
            None => self.window = None,
        }
    }
}

/// `Game_Message::Update`; the operation can come from a choice (the inn).
pub fn update(game: &mut Game) -> Option<AsyncOp> {
    game.message.window.as_ref()?;
    window_message::update(game)
}

/// Shows a message, also in the place of one that is there. Without a window it is lost.
pub fn set_pending_message(game: &mut Game, message: PendingMessage) {
    if game.message.window.is_some() {
        // Nobody reads it, but the original has it in saved games
        game.system.data.event_message_active = message.is_event_message;
        window_message::start_message_processing(game, message);
    }
}

/// A foreground event can also write below a message that a parallel one shows.
pub fn can_show_message(game: &Game, foreground: bool) -> bool {
    let window = game.message.window.as_ref();
    window.is_some_and(|window| window.allows_next_message(foreground))
}

pub fn is_message_pending(game: &Game) -> bool {
    let window = game.message.window.as_ref();
    window.is_some_and(WindowMessage::is_message_pending)
}

pub fn is_message_active(game: &Game) -> bool {
    let window = game.message.window.as_ref();
    window.is_some_and(|window| !window.allows_next_message(false))
}

/// `GetWindow()->FinishMessageProcessing()`
pub fn finish_message_processing(game: &mut Game) {
    window_message::finish_message_processing(game);
}

/// `ParseParam` of `\V[1]`: the number in brackets after the letter of a command, and where
/// the text goes on. 0 without brackets. `letter` is `N` for actors, where 0 is the first
/// member of the party.
///
/// M6 adds the lists of numbers of the Maniac patch.
pub fn parse_param(game: &Game, text: &[char], at: usize, letter: char) -> (i32, usize) {
    // `ParseVariable` has one level less than the others
    let depth = MAX_RECURSION - i32::from(letter == 'V');
    parse_param_with_depth(game, text, at, letter, depth)
}

fn parse_param_with_depth(
    game: &Game,
    text: &[char],
    mut at: usize,
    letter: char,
    depth: i32,
) -> (i32, usize) {
    if text.get(at) != Some(&'[') {
        return (0, at);
    }
    at += 1;
    let mut value = 0i32;
    let mut got_number = false;
    while let Some(character) = text.get(at).copied().filter(|c| *c != ']') {
        if let Some(digit) = character.to_digit(10) {
            value = value.wrapping_mul(10).wrapping_add(digit as i32);
            at += 1;
        } else if depth > 0
            && character == game.env.escape_char
            && matches!(text.get(at + 1), Some('V' | 'v'))
        {
            let variable_id;
            (variable_id, at) = parse_param_with_depth(game, text, at + 2, 'V', depth - 1);
            let number = game.variables.get(variable_id);
            // The digits come after those that are there, for 0 and 10 too
            let mut factor = 10i64;
            while value != 0 && factor < i64::from(number) {
                factor *= 10;
            }
            value = value.wrapping_mul(factor as i32).wrapping_add(number);
        } else {
            // The rest up to the bracket does not count
            while text.get(at).is_some_and(|c| *c != ']') {
                at += 1;
            }
            break;
        }
        got_number = true;
    }
    if letter == 'N' && value == 0 && got_number {
        value = game.party.actor_id(0).unwrap_or(0);
    }
    (value, (at + 1).min(text.len()))
}

/// Whether the message on the screen comes from a parallel event.
pub fn is_from_parallel_interpreter(game: &Game) -> bool {
    let window = game.message.window.as_ref();
    window.is_some_and(|window| !window.pending_message.from_foreground_interpreter)
}
