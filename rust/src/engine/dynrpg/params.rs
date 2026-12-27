//! Replaces parameters of the next command: `src/dynrpg_params.cpp`.
//!
//! What an event wants changed is applied to the next command of whichever event runs one. That
//! command is put back when it is done, see [`Interpreter::change_command`]. The lines of a message
//! and the choices behind it stay changed, in the frame that runs them.
//!
//! [`Interpreter::change_command`]: crate::engine::interpreter::Interpreter::change_command

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::Write;

use super::Call;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::output;
use crate::lcf::EventCommand;

const MESSAGE_LINES: usize = 4;
const RECORD_FOLDER: &str = "DynPlugins";
const RECORD_FILE: &str = "DynParamsRecord.txt";

/// Limits of this port: a loop can add more and more, and nothing takes it as long as there is no
/// `overwrite_next`.
const MAX_BYTES: usize = 1 << 24;
const MAX_CHANGES: usize = 1 << 16;

/// `State`: what the comments want changed
struct Changes {
    /// By the number of the parameter, from 1
    params: BTreeMap<i32, i32>,
    text: Option<String>,
    lines: Option<[String; MESSAGE_LINES]>,
    /// By the number of the choice, from 0
    choices: BTreeMap<i32, String>,
    /// The parameter that `add_param` sets if it gets only a value
    index: i32,
    /// They are complete: the next command gets them.
    overwrite: bool,
    /// Of all texts together, see [`MAX_BYTES`]
    bytes: usize,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            params: BTreeMap::new(),
            text: None,
            lines: None,
            choices: BTreeMap::new(),
            index: 5,
            overwrite: false,
            bytes: 0,
        }
    }
}

impl Changes {
    fn set_param(&mut self, number: i32, value: i32) {
        if self.params.len() < MAX_CHANGES {
            self.params.insert(number, value);
        }
    }

    /// `text`, or nothing if there is too much already
    fn limited<'a>(&mut self, text: &'a str) -> &'a str {
        if self.bytes + text.len() > MAX_BYTES {
            return "";
        }
        self.bytes += text.len();
        text
    }
}

#[derive(Default)]
pub struct ParamsPlugin {
    changes: Changes,
    /// `DebugLog` of `DynRPG.ini`: tells in the log what it does.
    debug_log: bool,
    /// Each command is written to a file.
    record: bool,
    /// Made anew by the first command
    record_file: Option<File>,
}

impl ParamsPlugin {
    /// The name of the library and of its section in `DynRPG.ini`
    pub const DLL_NAME: &str = "DynParams";

    pub fn new(game: &mut Game, _plugin: usize) -> Self {
        let debug_log = super::settings(game).get_integer("DynParams", "DebugLog");
        Self {
            debug_log: debug_log.unwrap_or(0) != 0,
            ..Default::default()
        }
    }

    /// False if the function is not one of this plugin. A wrong argument counts as 0 or as an
    /// empty text, after a warning.
    pub fn invoke(&mut self, game: &Game, call: &Call) -> bool {
        let Some(function) = call.function.strip_prefix("dynparams_") else {
            return false;
        };
        let int = |index| call.arg_or_default::<i32>(index).0;
        // The value behind the number of a line or choice
        let text = || match function.ends_with("_number") {
            true => int(1).to_string(),
            false => call.arg_or_default::<&str>(1).0.to_owned(),
        };
        let changes = &mut self.changes;
        match function {
            "start_record" => self.record = true,
            "stop_record" => self.record = false,
            "add_param" if call.args.len() == 1 => {
                changes.set_param(changes.index, int(0));
                changes.index = changes.index.wrapping_add(1);
            }
            "add_param" => {
                // This order for the warnings
                let value = int(1);
                changes.set_param(int(0), value);
            }
            "set_index" => changes.index = int(0),
            "append_string" => {
                // As it is written in the comment, with quotes and spaces
                let start = "@dynparams_append_string ".len();
                let comment = call.comment.get(start..).unwrap_or_default();
                let comment = changes.limited(comment);
                changes.text.get_or_insert_default().push_str(comment);
            }
            "append_number" => {
                let number = int(0).to_string();
                let number = changes.limited(&number);
                changes.text.get_or_insert_default().push_str(number);
            }
            "message_line_append_string" | "message_line_append_number" => {
                let line = int(0);
                let place = usize::try_from(line)
                    .ok()
                    .and_then(|line| line.checked_sub(1));
                let Some(place) = place.filter(|place| *place < MESSAGE_LINES) else {
                    output::warning(format_args!(
                        "{}: Message line {line} is not between 1 and {MESSAGE_LINES}",
                        call.function
                    ));
                    return true;
                };
                let text = text();
                let text = changes.limited(&text);
                changes.lines.get_or_insert_default()[place].push_str(text);
            }
            "choice_case_append_string" | "choice_case_append_number" => {
                let choice = int(0);
                if choice < 1 {
                    output::warning(format_args!(
                        "{}: Choice {choice} is not 1 or greater",
                        call.function
                    ));
                    return true;
                }
                let text = text();
                let text = changes.limited(&text);
                if changes.choices.len() < MAX_CHANGES {
                    (changes.choices.entry(choice - 1).or_default()).push_str(text);
                }
            }
            "overwrite_next" => {
                changes.overwrite = true;
                let frame = game.interpreter(call.interpreter).frame();
                let (event, line) = frame.map_or((0, 0), |frame| {
                    (frame.data.event_id, frame.data.current_command)
                });
                self.log(format_args!(
                    "Setting overwrite next flag to true: event {event}, line {line}"
                ));
            }
            "clear_params" => *changes = Changes::default(),
            "list_params" => self.list(),
            _ => return false,
        }
        true
    }

    /// False as long as `on_event_command` would do nothing.
    pub fn wants_commands(&self) -> bool {
        self.changes.overwrite || self.record
    }

    /// `OnEventCommand`: changes the command that runs now.
    pub fn on_event_command(&mut self, game: &mut Game, id: InterpreterId) {
        let interpreter = game.interpreter_mut(id);
        let Some(frame) = interpreter.frame() else {
            return;
        };
        let current = frame.data.current_command.max(0) as usize;
        let Some(command) = frame.commands.get(current) else {
            return;
        };
        if self.changes.overwrite && !is_skipped(command.code) {
            let mut command = command.clone();
            let changes = std::mem::take(&mut self.changes);
            self.log(format_args!(
                "Overwriting event line: command {}, event {}, line {current}",
                command.code, frame.data.event_id
            ));
            if let Some(frame) = interpreter.frame_mut() {
                self.apply(changes, &mut command, frame.commands.edit(), current);
            }
            interpreter.change_command(command);
        }
        if self.record {
            self.write_record(game, id);
        }
    }

    /// `Apply`: `command` is a copy of the one at `current`.
    fn apply(
        &self,
        changes: Changes,
        command: &mut EventCommand,
        commands: &mut [EventCommand],
        current: usize,
    ) {
        if let Some(text) = changes.text {
            self.log(format_args!(
                "Overwriting main string parameter with: '{text}'"
            ));
            command.string = text;
        }

        let behind = commands.get_mut(current + 1..).unwrap_or_default();
        if let Some([first, others @ ..]) = changes.lines {
            self.log(format_args!("Overwriting message line string parameters"));
            command.string = first;
            let lines = { &mut *behind }.iter_mut();
            let lines = lines.take_while(|line| line.code == EventCommand::SHOW_MESSAGE_2);
            for (number, (text, line)) in (1..).zip(others.into_iter().zip(lines)) {
                self.log(format_args!("Line {number}: '{text}'"));
                line.string = text;
            }
        }

        if !changes.choices.is_empty() {
            self.log(format_args!("Overwriting choice case string parameters"));
            self.apply_choices(&changes.choices, command.code, behind);
        }

        if !changes.params.is_empty() {
            self.log(format_args!("Overwriting number parameters"));
        }
        let count = command.parameters.len();
        for (number, value) in changes.params {
            let index = usize::try_from(number).ok().and_then(|n| n.checked_sub(1));
            let place = index.and_then(|index| command.parameters.get_mut(index));
            let Some(place) = place else {
                output::warning(format_args!(
                    "DynParams: Command {} has no parameter {number} (it has {count})",
                    command.code
                ));
                continue;
            };
            self.log(format_args!("Number parameter {number}: '{value}'"));
            *place = value;
        }
        self.log(format_args!("Overwriting of event line completed"));
    }

    /// The choices of a command that shows them, or of the one right behind a message.
    /// `behind` are the commands after it.
    fn apply_choices(&self, texts: &BTreeMap<i32, String>, code: i32, behind: &mut [EventCommand]) {
        let mut behind = behind.iter_mut();
        if code == EventCommand::SHOW_MESSAGE {
            let next = behind.find(|command| command.code != EventCommand::SHOW_MESSAGE_2);
            if next.is_none_or(|command| command.code != EventCommand::SHOW_CHOICE) {
                return;
            }
        } else if code != EventCommand::SHOW_CHOICE {
            return;
        }
        let mut nesting = 0;
        let mut choice = 0;
        for command in behind {
            match command.code {
                EventCommand::SHOW_CHOICE => nesting += 1,
                EventCommand::SHOW_CHOICE_END if nesting == 0 => break,
                EventCommand::SHOW_CHOICE_END => nesting -= 1,
                EventCommand::SHOW_CHOICE_OPTION if nesting == 0 => {
                    if let Some(text) = texts.get(&choice) {
                        self.log(format_args!("Choice case {}: '{text}'", choice + 1));
                        command.string = text.clone();
                    }
                    choice += 1;
                }
                _ => {}
            }
        }
    }

    /// Tells the player what is waiting. The library shows a box for it.
    fn list(&self) {
        let changes = &self.changes;
        for (number, value) in &changes.params {
            output::info(format_args!(
                "DynParams: Integer parameter {number}: {value}"
            ));
        }
        let text = changes.text.as_deref().unwrap_or_default();
        output::info(format_args!("DynParams: String parameter: \"{text}\""));
        for line in 0..MESSAGE_LINES {
            let text = changes.lines.as_ref().map_or("", |lines| &lines[line]);
            output::info(format_args!(
                "DynParams: Message line {} parameter: \"{text}\"",
                line + 1
            ));
        }
        for (choice, text) in &changes.choices {
            output::info(format_args!(
                "DynParams: Choice case {} parameter: \"{text}\"",
                choice + 1
            ));
        }
    }

    fn log(&self, text: fmt::Arguments) {
        if self.debug_log {
            output::debug(format_args!("DynParams: {text}"));
        }
    }

    /// `Record`: writes the command that runs now to a file for the maker of the game.
    fn write_record(&mut self, game: &Game, id: InterpreterId) {
        if self.record_file.is_none() {
            self.record_file = (game.files.save)
                .create_in_folder(RECORD_FOLDER, RECORD_FILE)
                .ok();
        }
        let Some(file) = &mut self.record_file else {
            output::warning(format_args!(
                "DynParams: Cannot write {RECORD_FOLDER}/{RECORD_FILE}"
            ));
            self.record = false;
            return;
        };
        let interpreter = game.interpreter(id);
        let index = interpreter.index().max(0) as usize;
        let commands = interpreter.frame().map(|frame| &frame.commands);
        let Some(command) = commands.and_then(|commands| commands.get(index)) else {
            return;
        };
        let mut text = format!(
            "EventCommand type: {}\nString parameter: \"{}\"\nNumber parameters:\n",
            command.code, command.string
        );
        for (number, value) in (1..).zip(&command.parameters) {
            text += &format!("{number}: {value}\n");
        }
        text += "\n";
        // The original does not notice if this fails
        let _ = file.write_all(text.as_bytes());
    }
}

/// `IsSkipped`: these are never changed, the next command is.
fn is_skipped(code: i32) -> bool {
    matches!(
        code,
        0 | EventCommand::END
            | EventCommand::SHOW_CHOICE_END
            | EventCommand::END_BATTLE
            | EventCommand::END_SHOP
            | EventCommand::END_INN
            | EventCommand::END_BRANCH
            | EventCommand::END_LOOP
            | EventCommand::END_BRANCH_B
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits() {
        let mut changes = Changes::default();
        for number in 0..2 * MAX_CHANGES as i32 {
            changes.set_param(number, 5);
        }
        assert_eq!(changes.params.len(), MAX_CHANGES);
        let text = "x".repeat(MAX_BYTES / 2);
        let lengths = [(); 3].map(|()| changes.limited(&text).len());
        assert_eq!(lengths, [MAX_BYTES / 2, MAX_BYTES / 2, 0]);
    }
}
