//! A message before it is shown: `src/pending_message.cpp`.

use super::game::Game;
use super::interpreter::InterpreterKey;
use super::message::parse_param;
use super::output;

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
        self.texts.push(insert_values(game, text));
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

/// `ApplyTextInsertingCommands` with `CommandCodeInserter`: replaces `\N[]` and `\V[]` and
/// removes control characters. M6 adds `\T[]` of the Maniac patch.
fn insert_values(game: &Game, text: &str) -> String {
    let text: Vec<char> = text.chars().filter(|c| !c.is_ascii_control()).collect();
    let mut result = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(character) = text.get(at).copied() {
        at += 1;
        if character != game.env.escape_char {
            result.push(character);
            continue;
        }
        let command = text.get(at).copied();
        at += 1;
        match command {
            Some('N' | 'n') => {
                let actor_id;
                (actor_id, at) = parse_param(game, &text, at, 'N');
                match game.actors.get(actor_id) {
                    Some(actor) => result += actor.name(&game.env),
                    None => {
                        output::warning(format_args!("Invalid Actor Id {actor_id} in message text"))
                    }
                }
            }
            Some('V' | 'v') => {
                let variable_id;
                (variable_id, at) = parse_param(game, &text, at, 'V');
                result += &game.variables.get(variable_id).to_string();
            }
            _ => {
                result.push(character);
                result.extend(command);
            }
        }
    }
    result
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
        let insert = |text| insert_values(&game, text);
        assert_eq!(insert("a\\v[2]b"), "a-34b");
        assert_eq!(insert("\\V[\\V[1]]"), "-34");
        // 1 and the value 2 are 12
        assert_eq!(insert("\\V[1\\V[1]]."), "0.");
        assert_eq!(insert("\\\\V[1] \\C[1]\t\\"), "\\\\V[1] \\C[1]\\");
        assert_eq!(insert("\\V 1 \\V[1"), "0 1 2");
        assert_eq!(insert("\\V[2x9]\\N[99]!"), "-34!");
    }
}
