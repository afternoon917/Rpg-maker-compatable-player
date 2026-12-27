//! Texts in the commands of events: `RewriteEventCommandMessage` with its `CommandIterator`.

use std::collections::VecDeque;

use super::Lookup;
use crate::lcf::EventCommand;
use crate::text::decode_utf8;

/// A line of a translation that begins another message box (`TRCUST_ADDMSG`)
const NEW_BOX: &str = "<easyrpg:new_page>";
/// Instead of a box: removes the message (`TRCUST_REMOVEMSG`).
const NO_BOX: &str = "<easyrpg:delete_page>";

const BOX_LINES: usize = 4;

/// The lines of a message box
type Lines = Vec<String>;

/// A list of commands that is read from the front, `done` is what is finished.
struct Commands<'a, 'd> {
    lookup: &'a mut Lookup<'d>,
    done: Vec<EventCommand>,
    rest: VecDeque<EventCommand>,
}

pub fn rewrite(lookup: &mut Lookup, list: &mut Vec<EventCommand>) {
    let mut commands = Commands {
        lookup,
        done: Vec::with_capacity(list.len()),
        rest: std::mem::take(list).into(),
    };
    while let Some(mut command) = commands.rest.pop_front() {
        match command.code {
            EventCommand::SHOW_MESSAGE => {
                commands.message(command);
                continue;
            }
            EventCommand::SHOW_CHOICE => {
                commands.done.push(command);
                commands.choice();
                continue;
            }
            EventCommand::CHANGE_HERO_NAME => {
                commands.lookup.replace("actors.name", &mut command.string);
            }
            // The question for the name of an actor
            EventCommand::CONDITIONAL_BRANCH
                if param(&command, 0) == 5 && param(&command, 2) == 1 =>
            {
                commands.lookup.replace("actors.name", &mut command.string);
            }
            EventCommand::CHANGE_HERO_TITLE => {
                commands.lookup.replace("actors.title", &mut command.string);
            }
            EventCommand::MANIAC_SHOW_STRING_PICTURE => {
                commands.string_picture(&mut command.string);
            }
            _ => {}
        }
        commands.done.push(command);
    }
    *list = commands.done;
}

fn param(command: &EventCommand, index: usize) -> i32 {
    command.parameters.get(index).copied().unwrap_or(0)
}

impl Commands<'_, '_> {
    /// `TranslateMessageStream`: the boxes of the translation, never none and none of them empty;
    /// `None` without a translation.
    fn boxes(&mut self, text: &str) -> Option<Vec<Lines>> {
        let text = self.lookup.find("", text)?;
        let text = decode_utf8(text);
        let mut boxes = vec![Lines::new()];
        for line in text.split('\n') {
            if line == NEW_BOX {
                boxes.push(Lines::new());
            } else if let Some(last) = boxes.last_mut() {
                last.push(line.to_owned());
            }
            if line == NO_BOX {
                break;
            }
        }
        for lines in &mut boxes {
            if lines.is_empty() {
                lines.push(String::new());
            }
        }
        Some(boxes)
    }

    /// A message with its other lines. More or fewer lines of the translation become more or fewer
    /// commands.
    fn message(&mut self, first: EventCommand) {
        let first_indent = first.indent;
        let mut old = vec![first];
        while let Some(next) =
            (self.rest).pop_front_if(|next| next.code == EventCommand::SHOW_MESSAGE_2)
        {
            old.push(next);
        }
        let lines: Vec<_> = old.iter().map(|command| command.string.as_str()).collect();
        let Some(mut boxes) = self.boxes(&lines.join("\n")) else {
            self.done.append(&mut old);
            return;
        };
        let mut lines = boxes.pop().unwrap_or_default();
        // The original takes the indent from the command behind the place, or from the last one
        let next_indent = self.rest.front().map(|command| command.indent);
        if lines.first().is_some_and(|line| line == NO_BOX) {
            old.clear();
            let last = self.done.last().map_or(0, |command| command.indent);
            self.insert_boxes(boxes, next_indent.unwrap_or(last));
            return;
        }
        lines.truncate(BOX_LINES);
        old.truncate(lines.len());
        let last_indent = old.last().map_or(0, |command| command.indent);
        while old.len() < lines.len() {
            old.push(show_message(false, next_indent.unwrap_or(last_indent)));
        }
        for (command, line) in old.iter_mut().zip(lines) {
            command.string = line;
        }
        self.insert_boxes(boxes, first_indent);
        self.done.append(&mut old);
    }

    /// The options of a choice, up to its end on the same level. Their number stays.
    fn choice(&mut self) {
        let Some(indent) = self.rest.front().map(|command| command.indent) else {
            return;
        };
        let is_end = |command: &EventCommand| {
            command.indent == indent && command.code == EventCommand::SHOW_CHOICE_END
        };
        // Without its end each choice goes through all commands again
        let commands = self.rest.iter().take(self.lookup.room);
        let mut size = 0;
        let mut options = Vec::new();
        let mut lines = Vec::new();
        for (place, command) in commands.take_while(|command| !is_end(command)).enumerate() {
            size += 1;
            let is_option = command.code == EventCommand::SHOW_CHOICE_OPTION;
            // Not the one for cancel
            if command.indent == indent && is_option && param(command, 0) < 4 {
                options.push(place);
                lines.push(command.string.as_str());
                size += command.string.len();
            }
        }
        let text = lines.join("\n");
        let has_room = self.lookup.spend(size).is_some();
        let (true, Some(&first)) = (has_room, options.first()) else {
            return;
        };
        let Some(mut boxes) = self.boxes(&text) else {
            return;
        };
        for (&place, line) in options.iter().zip(boxes.pop().unwrap_or_default()) {
            self.rest[place].string = line;
        }
        // Sic: they come behind the command of the choice
        if first == 0 {
            self.insert_boxes(boxes, indent);
            return;
        }
        // Those are read again
        let mut before: Vec<_> = self.rest.drain(..first).collect();
        before.append(&mut commands_of(boxes, indent));
        for command in before.into_iter().rev() {
            self.rest.push_front(command);
        }
    }

    fn insert_boxes(&mut self, boxes: Vec<Lines>, indent: i32) {
        self.done.extend(commands_of(boxes, indent));
    }

    /// `\x01text\x02more`: only the first text is translated. Its line breaks change in any case.
    fn string_picture(&mut self, string: &mut String) {
        const MARKS: [char; 3] = ['\x01', '\x02', '\x03'];
        let Some(text) = string.strip_prefix('\x01') else {
            return;
        };
        let (text, more) = text.split_at(text.find(MARKS).unwrap_or(text.len()));
        let mut text = text.replace("\r\n", "\n");
        self.lookup.replace("strpic", &mut text);
        *string = format!("\x01{text}{more}");
    }
}

/// `InsertMultiMessageBefore`. Sic: the last box comes first.
fn commands_of(boxes: Vec<Lines>, indent: i32) -> Vec<EventCommand> {
    let mut commands = Vec::new();
    for lines in boxes.into_iter().rev() {
        for (number, line) in lines.into_iter().enumerate() {
            let mut command = show_message(number == 0, indent);
            command.string = line;
            commands.push(command);
        }
    }
    commands
}

fn show_message(is_first: bool, indent: i32) -> EventCommand {
    EventCommand {
        code: match is_first {
            true => EventCommand::SHOW_MESSAGE,
            false => EventCommand::SHOW_MESSAGE_2,
        },
        indent,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::po::Dictionary;
    use super::*;

    /// Each choice has the options of all that come after it. Their number is what fits into a map.
    #[test]
    fn choices_without_an_end() {
        let command = |code, text: &str| EventCommand {
            code,
            string: text.into(),
            ..Default::default()
        };
        let file = b"msgid \"\"\nmsgstr \"\"\n\nmsgid \"a\"\nmsgstr \"b\"\n";
        let dictionary = &Dictionary::read(file, "").unwrap();
        for (count, expected) in [(5, "b"), (200_000, "a")] {
            let mut list = Vec::new();
            for _ in 0..count {
                list.push(command(EventCommand::SHOW_CHOICE, ""));
                list.push(command(EventCommand::SHOW_CHOICE_OPTION, "a"));
            }
            list.push(command(EventCommand::SHOW_MESSAGE, "a"));
            let room = 1 << 20;
            rewrite(&mut Lookup { dictionary, room }, &mut list);
            assert_eq!(list.len(), count * 2 + 1);
            assert_eq!(list.last().unwrap().string, expected);
        }
    }
}
