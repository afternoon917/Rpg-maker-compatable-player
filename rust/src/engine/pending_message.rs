//! A message before it is shown: `src/pending_message.cpp`.

use std::borrow::Cow;

use super::game::Game;
use super::interpreter::InterpreterKey;
use super::message::parse_param;
use super::output;
use crate::text::read_utf8;

/// What happens after a choice. The original keeps a function with a pointer to the
/// interpreter, which can be gone by then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceContinuation {
    pub interpreter: InterpreterKey,
    /// Depth of the command that asked
    pub indent: i32,
    pub kind: ChoiceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceKind {
    /// Goes to the branch of the option
    Choice,
    Inn {
        price: i32,
    },
}

#[derive(Clone, Debug)]
pub struct PendingMessage {
    pub texts: Vec<String>,
    /// First line with a choice
    pub choice_start: Option<usize>,
    pub choice_cancel_type: i32,
    pub choice_enabled: [bool; 8],
    pub choice_continuation: Option<ChoiceContinuation>,
    pub choice_reset_color: bool,
    /// 0 without an input
    pub num_input_digits: i32,
    pub num_input_variable: i32,
    pub word_wrapped: bool,
    pub show_gold_window: bool,
    pub enable_face: bool,
    pub is_event_message: bool,
    pub from_foreground_interpreter: bool,
}

impl Default for PendingMessage {
    fn default() -> Self {
        Self {
            texts: Vec::new(),
            choice_start: None,
            choice_cancel_type: 5,
            choice_enabled: [false; 8],
            choice_continuation: None,
            choice_reset_color: false,
            num_input_digits: 0,
            num_input_variable: 0,
            word_wrapped: false,
            show_gold_window: false,
            enable_face: true,
            is_event_message: false,
            from_foreground_interpreter: false,
        }
    }
}

impl PendingMessage {
    pub fn is_active(&self) -> bool {
        !self.texts.is_empty() || self.num_input_digits > 0
    }

    /// `PushLine`: replaces the commands for names and numbers in the text.
    pub fn push_line(&mut self, game: &Game, text: &str) {
        // `RemoveControlChars`
        let text: Cow<str> = match text.contains(|c: char| c.is_ascii_control()) {
            true => text.chars().filter(|c| !c.is_ascii_control()).collect(),
            false => text.into(),
        };
        let text = insert_values(game, &text, Inserter::CommandCode);
        self.texts.push(text);
    }

    pub fn push_choice(&mut self, game: &Game, text: &str, enabled: bool) {
        let start = *self.choice_start.get_or_insert(self.texts.len());
        if let Some(place) = self.choice_enabled.get_mut(self.texts.len() - start) {
            *place = enabled;
        }
        self.push_line(game, text);
    }

    /// Below the lines that are there already
    pub fn push_num_input(&mut self, variable_id: i32, digits: i32) {
        self.num_input_variable = variable_id;
        self.num_input_digits = digits;
    }

    /// The next line begins a new page.
    pub fn push_page_end(&mut self) {
        if self.texts.is_empty() {
            self.texts.push(String::new());
        }
        self.texts.last_mut().unwrap().push('\x0C');
    }

    pub fn choice_count(&self) -> usize {
        self.choice_start
            .map_or(0, |start| self.texts.len() - start)
    }
}

/// What the commands in a text stand for: a `CommandInserter`. All know `\N[]` and `\V[]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inserter {
    /// `DefaultCommandInserter`
    Default,
    /// `CommandCodeInserterNoRecurse`: with the Maniac patch `\T[]` is a string, in which
    /// `Default` is used.
    NoRecurse,
    /// `Game_Message::CommandCodeInserter`: the same with `NoRecurse` in the string
    CommandCode,
    /// `CommandCodeInserter` of `game_windows.cpp`: the string stays as it is.
    StringPicture,
    /// `ManiacsCommandInserter`: `\T[]` is a string, which stays as it is, and `\S[]` a switch.
    Maniac,
    /// `ManiacsCommandInserterHex`: also has hexadecimal digits for `\V[]`.
    ManiacHex,
}

/// Limit of this port for the bytes that are read and written for one text. Strings in strings
/// could take any time. What is longer ends there.
const MAX_BYTES: usize = 1 << 25;

/// `ApplyTextInsertingCommands`: replaces the commands that `inserter` knows.
pub fn insert_values(game: &Game, text: &str, inserter: Inserter) -> String {
    // Most texts have none
    if !text.contains(game.env.escape_char) {
        return text.to_owned();
    }
    insert_values_with_limit(game, text, inserter, &mut { MAX_BYTES })
}

fn insert_values_with_limit(
    game: &Game,
    text: &str,
    inserter: Inserter,
    left: &mut usize,
) -> String {
    *left = left.saturating_sub(text.len());
    let text: Vec<char> = text.chars().collect();
    let mut result = Vec::with_capacity(text.len());
    let mut at = 0;
    // The original takes one byte as the command. When that is the first of a longer
    // character and a value comes next, the other bytes are lost.
    let mut lost = 0;
    while let Some(character) = text.get(at).copied() {
        at += 1;
        let lost_here = std::mem::take(&mut lost);
        if character != game.env.escape_char {
            push(&mut result, character);
            continue;
        }
        let command = text.get(at).copied();
        at += 1;
        if let Some(command) = command {
            if let Some(value) = value_of_command(game, &text, &mut at, command, inserter, left) {
                result.truncate(result.len() - lost_here);
                result.extend(value.as_bytes());
                *left = left.saturating_sub(value.len());
                if *left == 0 {
                    break;
                }
                continue;
            }
            lost = command.len_utf8() - 1;
        }
        push(&mut result, character);
        if let Some(command) = command {
            push(&mut result, command);
        }
    }
    read_utf8(&result)
}

/// Calls the inserter. `at` is behind the letter. `None` if this command stays in the text.
fn value_of_command(
    game: &Game,
    text: &[char],
    at: &mut usize,
    command: char,
    inserter: Inserter,
    left: &mut usize,
) -> Option<String> {
    let letter = command.to_ascii_uppercase();
    let is_known = match letter {
        'N' | 'V' => true,
        'S' => matches!(inserter, Inserter::Maniac | Inserter::ManiacHex),
        'T' => match inserter {
            Inserter::Default => false,
            Inserter::NoRecurse | Inserter::CommandCode | Inserter::StringPicture => {
                game.env.is_patch_maniac()
            }
            Inserter::Maniac | Inserter::ManiacHex => true,
        },
        _ => false,
    };
    if !is_known {
        return None;
    }
    let number;
    (number, *at) = parse_param(game, text, *at, letter);
    Some(match letter {
        'N' => {
            let actor = game.actors.get(number);
            if actor.is_none() {
                output::warning(format_args!("Invalid Actor Id {number} in message text"));
            }
            actor.map_or(String::new(), |actor| actor.name(&game.env).into())
        }
        'V' if inserter == Inserter::ManiacHex => format!("{:x}", game.variables.get(number)),
        'V' => game.variables.get(number).to_string(),
        'S' if game.switches.get(number) => "ON".into(),
        'S' => "OFF".into(),
        _ => {
            let string = game.strings.get(number);
            let inner = match inserter {
                Inserter::CommandCode => Inserter::NoRecurse,
                Inserter::NoRecurse => Inserter::Default,
                _ => return Some(string.to_owned()),
            };
            insert_values_with_limit(game, string, inner, left)
        }
    })
}

fn push(bytes: &mut Vec<u8>, character: char) {
    bytes.extend(character.encode_utf8(&mut [0; 4]).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};
    use crate::engine::variables::Op;

    #[test]
    fn values_are_inserted() {
        let mut game = game_with(database(), map_with(vec![]));
        game.variables.op(1, Op::Set, 2);
        game.variables.op(2, Op::Set, -34);
        let insert = |text| {
            let mut message = PendingMessage::default();
            message.push_line(&game, text);
            message.texts.remove(0)
        };
        assert_eq!(insert("a\\v[2]b"), "a-34b");
        assert_eq!(insert("\\V[\\V[1]]"), "-34");
        // 1 and the value 2 are 12
        assert_eq!(insert("\\V[1\\V[1]]."), "0.");
        assert_eq!(insert("\\\\V[1] \\C[1]\t\\"), "\\\\V[1] \\C[1]\\");
        assert_eq!(insert("\\V 1 \\V[1"), "0 1 2");
        assert_eq!(insert("\\V[2x9]\\N[99]!"), "-34!");
        // Two of the three bytes are lost, the first one takes two others with it
        assert_eq!(insert("\\\u{3042}\\V[2]!"), "\\4!");
        assert_eq!(insert("\\\u{3042}\\C[2]!"), "\\\u{3042}\\C[2]!");
    }
    #[test]
    fn values_of_the_maniac_patch() {
        let mut game = game_with(database(), map_with(vec![]));
        game.variables.op(1, Op::Set, 2);
        game.variables.op(2, Op::Set, -34);
        game.variables.op(3, Op::Set, 300);
        game.switches.set(1, true);
        for (id, text) in [(1, "one \\V[1]"), (2, "\\T[1]+"), (3, "2"), (4, "4\\T[4]")] {
            game.strings.set(id, text.into()).unwrap();
        }
        let line = |game: &Game, text| {
            let mut message = PendingMessage::default();
            message.push_line(game, text);
            message.texts.remove(0)
        };
        assert_eq!(line(&game, "\\T[1]"), "\\T[1]");
        game.env.config.patch_maniac = 1;
        assert_eq!(line(&game, "\\t[1]\\T[\\v[1]]"), "one 2one 2+");
        // Only variables can be in the brackets.
        assert_eq!(line(&game, "\\T[\\T[3]]\\T[9]!"), "]!");
        assert_eq!(line(&game, "\\S[1]"), "\\S[1]");
        // One that contains itself comes to an end.
        assert!(line(&game, "\\T[4]").len() < 100);

        let insert = |text, inserter| insert_values(&game, text, inserter);
        assert_eq!(insert("\\V[2]\\S[1]\\s[2]", Inserter::Maniac), "-34ONOFF");
        assert_eq!(insert("\\V[3]", Inserter::ManiacHex), "12c");
    }

    /// Strings that contain others many times do not fill the memory.
    #[test]
    fn many_strings_in_strings() {
        let mut game = game_with(database(), map_with(vec![]));
        game.env.config.patch_maniac = 1;
        let many = "\\T[1]".repeat(2000);
        game.strings.set(1, many.clone()).unwrap();
        let text = insert_values(&game, &many, Inserter::CommandCode);
        assert!(text.len() < 1 << 27);
    }
}
