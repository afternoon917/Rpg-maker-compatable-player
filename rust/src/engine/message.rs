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
pub fn parse_param(game: &Game, text: &[char], at: usize, letter: char) -> (i32, usize) {
    // `ParseVariable` has one level less than the others
    let depth = MAX_RECURSION - i32::from(letter == 'V');
    parse_param_with_depth(game, text, at, letter, depth, &mut None)
}

/// `ParseParam` with `parse_array`: the first two numbers in brackets, with commas between them.
/// The Maniac patch has them for colors and symbols. Without brackets there is none.
pub fn parse_param_list(game: &Game, text: &[char], at: usize) -> ([Option<i32>; 2], usize) {
    if text.get(at) != Some(&'[') {
        return ([None; 2], at);
    }
    let mut numbers = Some([None; 2]);
    let (last, at) = parse_param_with_depth(game, text, at, ' ', MAX_RECURSION, &mut numbers);
    let mut numbers = numbers.unwrap_or_default();
    add_number(&mut numbers, last);
    (numbers, at)
}

/// More than two are not used.
fn add_number(numbers: &mut [Option<i32>; 2], number: i32) {
    if let Some(place) = numbers.iter_mut().find(|place| place.is_none()) {
        *place = Some(number);
    }
}

fn parse_param_with_depth(
    game: &Game,
    text: &[char],
    mut at: usize,
    letter: char,
    depth: i32,
    numbers: &mut Option<[Option<i32>; 2]>,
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
            && character == ','
            && let Some(numbers) = numbers
        {
            add_number(numbers, std::mem::take(&mut value));
            at += 1;
        } else if depth > 0
            && character == game.env.escape_char
            && matches!(text.get(at + 1), Some('V' | 'v'))
        {
            let variable_id;
            (variable_id, at) =
                parse_param_with_depth(game, text, at + 2, 'V', depth - 1, &mut None);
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

/// The color of `\C[1]`, and with the Maniac patch any number and also `\C[column,row]`.
pub fn parse_color(game: &Game, text: &[char], at: usize) -> (i32, usize) {
    if !game.env.is_patch_maniac() {
        let (color, at) = parse_param(game, text, at, 'C');
        return (if color > 19 { 0 } else { color }, at);
    }
    let (numbers, at) = parse_param_list(game, text, at);
    let color = match numbers {
        [Some(column), Some(row)] => row.wrapping_mul(10).wrapping_add(column),
        [color, _] => color.unwrap_or(0),
    };
    (color, at)
}

/// Whether the message on the screen comes from a parallel event.
pub fn is_from_parallel_interpreter(game: &Game) -> bool {
    let window = game.message.window.as_ref();
    window.is_some_and(|window| !window.pending_message.from_foreground_interpreter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};
    use crate::engine::variables::Op;

    fn game() -> Game {
        let mut game = game_with(database(), map_with(vec![]));
        game.party.data.party = vec![3];
        game.variables.set_data(Vec::new());
        game
    }

    fn set(game: &mut Game, id: i32, value: i32) {
        game.variables.op(id, Op::Set, value);
    }

    /// The number, and how much of the text is behind it. `text` is without the escape character
    /// and the letter.
    fn parse(game: &Game, text: &str, letter: char) -> (i32, usize) {
        let text: Vec<char> = text.chars().collect();
        let (number, at) = parse_param(game, &text, 0, letter);
        (number, text.len() - at)
    }

    /// The cases of `tests/parse.cpp`
    #[test]
    fn numbers_in_brackets() {
        let mut game = game();
        for (text, number, left) in [
            ("[1]", 1, 0),
            ("[2]", 2, 0),
            ("[3]HelloWorld", 3, 10),
            ("[55]HelloWorld", 55, 10),
            ("[999]", 999, 0),
            ("[A]", 0, 0),
            ("[2A]", 2, 0),
            ("[A2]", 0, 0),
            ("[2A2]", 2, 0),
            ("[]", 0, 0),
            ("[", 0, 0),
            ("[2", 2, 0),
            ("", 0, 0),
            ("[01]", 1, 0),
            ("[3,4]", 3, 0),
        ] {
            for letter in ['N', 'V', 'C', 'S', 'T'] {
                assert_eq!(parse(&game, text, letter), (number, left), "{letter}{text}");
            }
        }
        // The first one of the party
        for text in ["[0]", "[000]", r"[\v[0]]", r"[\v[0]\v[0]]"] {
            assert_eq!(parse(&game, text, 'N'), (3, 0), "{text}");
            assert_eq!(parse(&game, text, 'C'), (0, 0), "{text}");
        }
        set(&mut game, 1, 2);
        set(&mut game, 2, 3);
        assert_eq!(parse(&game, r"[\v[2]\v[1]]", 'N'), (32, 0));
        assert_eq!(parse(&game, r"[\v[1]\v[0]]", 'N'), (20, 0));
        set(&mut game, 2, 50);
        for letter in ['N', 'V', 'C', 'S', 'T'] {
            assert_eq!(parse(&game, r"[\v[\v[1]]]", letter), (50, 0));
        }
        // The levels of RPG_RT
        let text: Vec<char> = r"[\v[\v[1]]]".chars().collect();
        let deep =
            |letter, depth| parse_param_with_depth(&game, &text, 0, letter, depth, &mut None);
        assert_eq!(deep('N', 1), (3, text.len() - 1));
        assert_eq!(deep('C', 1), (0, text.len() - 1));
        game.env.escape_char = '\u{3c3}';
        assert_eq!(parse(&game, "[\u{3c3}v[1]]", 'N'), (2, 0));
    }

    #[test]
    fn colors_with_two_numbers() {
        let mut game = game();
        set(&mut game, 1, 7);
        let color = |game: &Game, text: &str| {
            let text: Vec<char> = text.chars().collect();
            let (color, at) = parse_color(game, &text, 0);
            (color, text.len() - at)
        };
        assert_eq!(color(&game, "[19]"), (19, 0));
        assert_eq!(color(&game, "[20]"), (0, 0));
        assert_eq!(color(&game, "[3,1]"), (3, 0));
        game.env.config.patch_maniac = 1;
        assert_eq!(color(&game, "[20]"), (20, 0));
        assert_eq!(color(&game, "[3,10]"), (103, 0));
        assert_eq!(color(&game, "[32,4]Hello"), (72, 5));
        assert_eq!(color(&game, "[3,0004]"), (43, 0));
        assert_eq!(color(&game, "[3,a]HelloWorld"), (3, 10));
        assert_eq!(color(&game, "[3,]"), (3, 0));
        assert_eq!(color(&game, r"[3,\v[1]]"), (73, 0));
        assert_eq!(color(&game, "[3,1,2]"), (13, 0));
        assert_eq!(color(&game, "3"), (0, 1));
    }
}
