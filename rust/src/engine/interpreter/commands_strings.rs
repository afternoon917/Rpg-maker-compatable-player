//! Commands for string variables: `src/game_interpreter.cpp`, and the names that they can read
//! from the database: `src/maniac_patch.cpp`.

use super::command::Command;
use super::shared::value_or_variable;
use crate::engine::actors::Actor;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::json::{self, Json, JsonError};
use crate::engine::output;
use crate::engine::strings::{self, Operation, Stopped, StringTarget};
use crate::engine::variables::Op;
use crate::lcf;
use crate::text::atoi;

/// `CommandManiacControlStrings`
pub fn command_maniac_control_strings(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if game.env.is_patch_maniac() {
        // It has written a warning if it has stopped.
        let _ = control_strings(game, com);
    }
    true
}

fn control_strings(game: &mut Game, com: &Command) -> Result<(), Stopped> {
    // Digits of the first parameter: what the numbers of the strings mean, then the same for each
    // argument
    let mode = |index: u32| com.param(0) >> (4 * index) & 15;
    let is_range = com.param(0) & 1 != 0;
    let (mut first, mut last) = match mode(0) {
        0 => (com.param(1), com.param(1)),
        1 => (com.param(1), com.param(2)),
        2 => [game.variables.get(com.param(1)); 2].into(),
        3 => [1, 2]
            .map(|index| game.variables.get(com.param(index)))
            .into(),
        // An expression is not supported. The original goes on with any numbers.
        4 => return Ok(()),
        _ => (0, 0),
    };
    if last < first {
        (first, last) = (last, first);
    }
    let [operation, function, flags, _] = com.param(3).to_le_bytes();
    let target = StringTarget {
        id: first,
        hex: flags & 2 != 0,
        extract: flags & 4 != 0,
    };
    let args = [4, 5, 6, 7].map(|index| com.param(index));
    let modes = [1, 2, 3].map(mode);
    let number = |game: &Game, index: usize| value_or_variable(game, modes[index], args[index]);
    // The first argument of most operations. Copied, because it can be changed.
    let text = |game: &Game| {
        let strings = &game.strings;
        (strings.get_with_mode(com.string, modes[0], args[0], &game.variables)).to_owned()
    };

    let result;
    let operation = match operation {
        0 | 1 => {
            let only_first = flags & 8 != 0;
            result = make_text(
                game, com.string, operation, function, modes, args, only_first,
            )?;
            match operation {
                0 => Operation::Assign(&result),
                _ => Operation::Append(&result),
            }
        }
        2 => {
            let variable = args[0];
            if !is_range {
                let number = strings::store_number(game, target, variable);
                game.variables.op(variable, Op::Set, number);
                return Ok(());
            }
            Operation::ToNumber { variable }
        }
        3 => Operation::Length { variable: args[0] },
        4 => {
            result = text(game);
            Operation::Find {
                text: &result,
                variable: number(game, 1),
                begin: number(game, 2),
            }
        }
        5 => {
            result = text(game);
            Operation::Split {
                delimiter: &result,
                output: number(game, 1),
                variable: number(game, 2),
            }
        }
        7 => {
            let name = text(game);
            strings::write_file(game, target, &name, number(game, 1));
            return Ok(());
        }
        8 => {
            // Here a range is the number of lines. The mode of the output is not used.
            let count = if is_range {
                i64::from(last) - i64::from(first)
            } else {
                0
            };
            return strings::pop_lines(game, target, count + 1, args[0]);
        }
        9 | 10 => {
            result = text(game);
            Operation::Match {
                expression: &result,
                variable: number(game, 1),
                begin: number(game, 2),
                output: if operation == 9 { -1 } else { args[3] },
            }
        }
        _ => {
            output::warning(format_args!(
                "Unknown or unimplemented string operation {operation}"
            ));
            return Ok(());
        }
    };
    if is_range {
        strings::apply_to_range(game, target, last, operation)
    } else {
        strings::apply(game, target, operation)
    }
}

/// The new text for the operations 0 and 1
fn make_text(
    game: &Game,
    text: &str,
    operation: u8,
    function: u8,
    modes: [i32; 3],
    args: [i32; 4],
    only_first: bool,
) -> Result<String, Stopped> {
    let number = |index: usize| value_or_variable(game, modes[index], args[index]);
    let first_text = || {
        let strings = &game.strings;
        strings.get_with_mode(text, modes[0], args[0], &game.variables)
    };
    // `text` holds all constant ones, one after the other.
    let mut position = 0;
    let mut next_text = |index: usize| {
        let (mode, arg) = (modes[index], args[index]);
        (game.strings).get_with_mode_and_position(text, mode, arg, &mut position, &game.variables)
    };
    match function {
        // A string, a number or a switch, filled up to a length
        0 => {
            let text = first_text().to_owned();
            strings::prepend_min(text, number(1), ' ')
        }
        1 => {
            let value = number(0);
            strings::prepend_min(value.to_string(), number(1), '0')
        }
        2 => {
            let switch_id = match modes[0] {
                1 => game.variables.get(args[0]),
                _ => args[0],
            };
            let length = number(1);
            let value = if game.switches.get(switch_id) {
                "ON"
            } else {
                "OFF"
            };
            strings::prepend_min(value.into(), length, ' ')
        }
        3 => Ok(lcf_name(game, args[0], number(1), args[2] != 0)),
        4 => Ok(lcf_description(game, args[0], number(1), args[2] != 0)),
        6 => Ok([0, 1, 2].map(next_text).concat()),
        7 => {
            let index = number(1);
            let base = next_text(0);
            Ok(strings::insert(base, next_text(2), index))
        }
        8 => {
            let [base, search, replacement] = [0, 1, 2].map(next_text);
            strings::replace_all(base, search, replacement)
        }
        9 => {
            let (begin, length) = (number(1), number(2));
            Ok(strings::substring(first_text(), begin, length).to_owned())
        }
        10 => {
            let delimiter = first_text();
            let first = value_or_variable(game, modes[1] % 2, args[1]);
            strings::join(game, delimiter, first, number(2), modes[1] >= 2)
        }
        12 => strings::read_file(game, first_text(), args[1]),
        13 => {
            let (begin, length) = (number(1), number(2));
            Ok(strings::erase(first_text(), begin, length))
        }
        14 => {
            let [base, search, replacement] = [0, 1, 2].map(next_text);
            strings::regex_replace(base, search, replacement, only_first)
        }
        _ => {
            // As in the original this names the operation, and the text is empty.
            output::warning(format_args!(
                "Unknown or unimplemented string sub-operation {operation}"
            ));
            Ok(String::new())
        }
    }
}

/// The entry of a list in the database, with a warning if there is none
fn entry<'a, T>(list: &'a [T], id: i32, kind: &str, what: &str) -> Option<&'a T> {
    let entry = lcf::element(list, id);
    if entry.is_none() {
        output::warning(format_args!("Unable to read {kind} {what}: {id}"));
    }
    entry
}

/// `ManiacPatch::GetLcfName`: the name of something in the database, or its present name with
/// `is_dynamic`
fn lcf_name(game: &Game, data_type: i32, id: i32, is_dynamic: bool) -> String {
    let db = &game.env.db;
    macro_rules! name {
        ($list:ident, $kind:literal, $id:expr) => {
            entry(&db.$list, $id, $kind, "name").map(|entry| &*entry.name)
        };
        ($list:ident, $kind:literal) => {
            Some(name!($list, $kind, id).unwrap_or_default())
        };
    }
    let name = match data_type {
        0 if is_dynamic => game.actors.get(id).map(|actor| actor.name(&game.env)),
        0 => name!(actors, "Actor"),
        1 => name!(skills, "Skill"),
        2 => name!(items, "Item"),
        3 => name!(enemies, "Enemy"),
        4 => name!(troops, "Troop"),
        5 => name!(terrains, "Terrain"),
        6 => name!(attributes, "Attribute"),
        7 => name!(states, "State"),
        8 => name!(animations, "Animation"),
        9 => name!(chipsets, "Chipset"),
        10 => Some(lcf::element(&db.switches, id).map_or("", |switch| &switch.name)),
        11 => Some(lcf::element(&db.variables, id).map_or("", |variable| &variable.name)),
        // The names of strings are not supported.
        12 => Some(""),
        // The original crashes for an ID below 1.
        13 => lcf::element(&db.commonevents, id).map(|event| &*event.name),
        14 => name!(classes, "Class"),
        15 => name!(battleranimations, "BattlerAnimation"),
        16 => {
            let map = game.env.tree.maps.iter().find(|map| map.id == id);
            Some(map.map_or("", |map| &map.name))
        }
        17 => (game.event_index(id)).map(|index| &*game.event(index).event.name),
        // A place in the party
        18 => party_actor(game, id).map(|(id, actor)| match is_dynamic {
            true => actor.name(&game.env),
            false => name!(actors, "Actor", id).unwrap_or_default(),
        }),
        _ => None,
    };
    let name = name.unwrap_or_else(|| {
        output::warning(format_args!(
            "GetLcfName: Unsupported data_type {data_type} {id}"
        ));
        ""
    });
    name.to_owned()
}

/// The actor at a place in the party, and its ID
fn party_actor(game: &Game, place: i32) -> Option<(i32, &Actor)> {
    let id = game.party.actor_id(usize::try_from(place).ok()?)?;
    Some((id, game.actors.get(id)?))
}

/// `ManiacPatch::GetLcfDescription`: also the title of an actor
fn lcf_description(game: &Game, data_type: i32, id: i32, is_dynamic: bool) -> String {
    let db = &game.env.db;
    let title = |id| entry(&db.actors, id, "Actor", "description").map_or("", |actor| &actor.title);
    let description = match data_type {
        0 if is_dynamic => game.actors.get(id).map(|actor| actor.title(&game.env)),
        0 => Some(title(id)),
        1 => {
            let skill = entry(&db.skills, id, "Skill", "description");
            Some(skill.map_or("", |skill| &skill.description))
        }
        2 => {
            let item = entry(&db.items, id, "Item", "description");
            Some(item.map_or("", |item| &item.description))
        }
        // As in the original this is not the actor at the place `id` but the one with this ID.
        18 => party_actor(game, id).map(|(_, actor)| match is_dynamic {
            true => actor.title(&game.env),
            false => title(id),
        }),
        _ => None,
    };
    let description = description.unwrap_or_else(|| {
        output::warning(format_args!(
            "GetLcfDescription: Unsupported data_type {data_type} {id}"
        ));
        ""
    });
    description.to_owned()
}

/// What `CommandEasyRpgProcessJson` reads from or writes to
#[derive(Clone, Copy)]
struct Value {
    /// 0 is a switch, 1 a variable and 2 a string.
    kind: i32,
    id: i32,
}

impl Value {
    fn warn(self) {
        let kind = self.kind;
        output::warning(format_args!(
            "CommandEasyRpgProcessJson: Unsupported var_type {kind}"
        ));
    }

    fn get(self, game: &Game) -> String {
        match self.kind {
            0 => i32::from(game.switches.get(self.id)).to_string(),
            1 => game.variables.get(self.id).to_string(),
            2 => game.strings.get(self.id).to_owned(),
            _ => {
                self.warn();
                String::new()
            }
        }
    }

    /// Nothing is refreshed here.
    fn set(self, game: &mut Game, value: &str) -> Result<(), Stopped> {
        let number = || atoi(value.as_bytes());
        match self.kind {
            0 => {
                game.switches.set(self.id, number() != 0);
            }
            1 => {
                game.variables.op(self.id, Op::Set, number());
            }
            2 => strings::assign(game, self.id.into(), value)?,
            _ => self.warn(),
        }
        Ok(())
    }
}

/// Where the JSON text comes from
enum Source {
    Constant(Json),
    String(i32),
}

/// `CommandEasyRpgProcessJson`
pub fn command_easyrpg_process_json(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if game.env.has_easyrpg_extensions() {
        // It has written a warning if it has stopped.
        let _ = process_json(game, com);
    }
    true
}

fn process_json(game: &mut Game, com: &Command) -> Result<(), Stopped> {
    let operation = value_or_variable(game, com.param(0), com.param(1));
    let mut position = 0;
    let mut text = |mode, arg| {
        let (strings, variables) = (&game.strings, &game.variables);
        strings.get_with_mode_and_position(com.string, mode, arg, &mut position, variables)
    };
    let mut path = text(com.param(8), com.param(9)).to_owned();
    let warn_for = |text: &str| output::warning(format_args!("JSON Parse error for {text}"));
    let mut source = if com.param(2) == 0 {
        let text = text(0, com.param(3));
        let Some(json) = Json::parse(text) else {
            warn_for(text);
            return Ok(());
        };
        Source::Constant(json)
    } else {
        let id = value_or_variable(game, com.param(2).wrapping_sub(1), com.param(3));
        if game.strings.parse_json(id).is_none() {
            warn_for(game.strings.get(id));
            return Ok(());
        }
        Source::String(id)
    };
    let target = Value {
        kind: value_or_variable(game, com.param(4), com.param(5)),
        id: value_or_variable(game, com.param(6), com.param(7)),
    };

    let flags = com.param(10);
    let (extract, extract_hex) = (flags & 1 != 0, flags & 2 != 0);
    let (pretty_print, keys_in_object) = (flags & 4 != 0, flags & 8 != 0);
    if extract || extract_hex {
        path = strings::extract(game, &path, !extract);
    }
    if !json::check_pointer(&path) {
        return Ok(());
    }
    if target.kind == 2 && !game.env.is_patch_maniac() {
        output::warning(format_args!(
            "CommandEasyRpgProcessJson: String operations require Maniac Patch support"
        ));
        return Ok(());
    }

    // These change the source.
    let mut new_value = String::new();
    if let 1 | 5 | 6 = operation {
        if let Source::Constant(_) = source {
            output::warning(format_args!(
                "CommandEasyRpgProcessJson: Cannot modify constant JSON string"
            ));
            return Ok(());
        }
        if operation != 5 {
            new_value = target.get(game);
        }
    }
    let json = match &mut source {
        Source::Constant(json) => json,
        Source::String(id) => match game.strings.parse_json(*id) {
            Some(json) => json,
            None => return Ok(()),
        },
    };
    let results = run(
        json,
        operation,
        &path,
        target.kind,
        &new_value,
        keys_in_object,
    );
    let (for_target, for_source) = results.map_err(|error| {
        // The original ends here with an exception that nobody catches. It can have changed
        // some of the values.
        output::warning(format_args!("CommandEasyRpgProcessJson: {error}"));
        if let Source::String(id) = source {
            game.strings.forget_json(id);
        }
        Stopped
    })?;
    if let Some(value) = for_target {
        target.set(game, &value)?;
    }
    if let (Some(text), Source::String(id)) = (for_source, &source) {
        strings::assign(game, (*id).into(), &text)?;
    }

    if target.kind == 2 && pretty_print {
        // Whatever the operation was
        let json = Json::parse(game.strings.get(target.id));
        if let Some(Ok(text)) = json.map(|json| json.dump(Some(2))) {
            strings::assign(game, target.id.into(), &text)?;
        }
    }
    Ok(())
}

/// Does one operation. Returns the new values of the target and of the source, if they get one.
fn run(
    json: &mut Json,
    operation: i32,
    path: &str,
    target_kind: i32,
    new_value: &str,
    keys_in_object: bool,
) -> Result<(Option<String>, Option<String>), JsonError> {
    let unless_empty = |text: String| Some(text).filter(|text| !text.is_empty());
    Ok(match operation {
        0 => (Some(json.get_value(path)?), None),
        1 => (None, Some(json.set_value(path, new_value)?)),
        2 => {
            let length = json.length(path)?;
            let value = match target_kind {
                0 => length.min(1),
                _ => length,
            };
            (Some(value.to_string()), None)
        }
        3 => {
            let keys = json.keys(path)?;
            // As in the original quotes in the keys are not marked.
            let list = keys.iter().map(|key| format!("\"{key}\""));
            let list = format!("[{}]", list.collect::<Vec<_>>().join(","));
            let text = match keys_in_object {
                true => format!("{{ \"keys\": {list} }}"),
                false => list,
            };
            (Some(text), None)
        }
        4 => {
            let kind = json.type_name(path)?;
            let value = match target_kind {
                // The original takes the character with the number 0 or 1, not the digit, so
                // that a switch is always off.
                0 => "",
                1 => match kind {
                    "object" => "1",
                    "array" => "2",
                    "string" => "3",
                    "number" => "4",
                    "boolean" => "5",
                    "null" => "6",
                    _ => "0",
                },
                _ => kind,
            };
            (Some(value.into()), None)
        }
        5 => (None, unless_empty(json.remove_value(path)?)),
        6 => (None, unless_empty(json.push_value(path, new_value)?)),
        7 => {
            let (text, element) = json.pop_value(path)?;
            match unless_empty(text) {
                None => (None, None),
                text => (Some(element), text),
            }
        }
        8 => (Some(i32::from(json.contains(path)?).to_string()), None),
        _ => {
            output::warning(format_args!(
                "CommandEasyRpgProcessJson: Invalid Operation {operation}"
            ));
            (None, None)
        }
    })
}

/// Runs one of the commands of this file. Returns whether the original would go on after it, so
/// that random commands can be compared.
#[cfg(test)]
pub fn try_command(game: &mut Game, command: &lcf::EventCommand) -> bool {
    let run = match command.code {
        lcf::EventCommand::MANIAC_CONTROL_STRINGS => control_strings,
        _ => process_json,
    };
    run(game, &Command::new(command, 8)).is_ok()
}
