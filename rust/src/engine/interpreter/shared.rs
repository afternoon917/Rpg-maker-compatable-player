//! Reading the parameters of commands: `src/game_interpreter_shared.cpp`.

use super::command::Command;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::maniac_patch;
use crate::lcf::MoveCommand;

/// Which targets a command knows besides those that all know.
#[derive(Clone, Copy, Debug, Default)]
pub struct TargetSupport {
    pub range_indirect: bool,
    pub expressions: bool,
}

/// `DecodeTargetEvaluationMode`: the first and the last ID that a command is for, from its
/// first three parameters. `None` if the way is not supported.
pub fn decode_target_evaluation_mode(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
    support: TargetSupport,
) -> Option<(i32, i32)> {
    let maniac = game.env.is_patch_maniac();
    let variables = &game.variables;
    let variable = |index| variables.get(com.param(index));
    let (first, last) = match com.param(0) {
        0 => (com.param(1), com.param(1)),
        1 => (com.param(1), com.param(2)),
        2 => (variable(1), variable(1)),
        3 if support.range_indirect && maniac => (variable(1), variable(2)),
        4 if support.expressions && maniac => {
            let codes = com.sized_params(usize::try_from(com.param(1)).unwrap_or(usize::MAX));
            let value = maniac_patch::parse_expression(game, id, codes);
            return Some((value, value));
        }
        3 | 4 => return None,
        _ => (0, 0),
    };
    if maniac && last < first {
        return Some((last, first));
    }
    Some((first, last))
}

/// `ValueOrVariable`: 0 is a constant and 1 a variable, the others are from the Maniac patch.
pub fn value_or_variable(game: &Game, mode: i32, value: i32) -> i32 {
    match mode {
        0 => value,
        1 => game.variables.get(value),
        _ if !game.env.is_patch_maniac() => -1,
        2 => game.variables.get_indirect(value),
        3 => game.switches.get(value).into(),
        4 => game.switches.get(game.variables.get(value)).into(),
        _ => -1,
    }
}

/// `ValueOrVariableBitfield(mode, shift, val)`: the mode is one digit of a hexadecimal number.
pub fn value_or_variable_digit(game: &Game, mode: i32, shift: u32, value: i32) -> i32 {
    value_or_variable(game, (mode >> (shift * 4)) & 0xF, value)
}

/// `ValueOrVariableBitfield(com, mode_idx, shift, val_idx)`: without the Maniac patch the
/// parameter is the value.
pub fn value_or_variable_bitfield(
    game: &Game,
    com: &Command,
    mode_index: usize,
    shift: u32,
    value_index: usize,
) -> i32 {
    let value = com.param(value_index);
    if game.env.is_patch_maniac() && com.param_count() > mode_index.max(value_index) {
        return value_or_variable_digit(game, com.param(mode_index), shift, value);
    }
    value
}

/// `ManiacBitmask`: the Maniac patch uses the other bits of a parameter for more.
pub fn maniac_bitmask(game: &Game, value: i32, mask: i32) -> i32 {
    if game.env.is_patch_maniac() {
        value & mask
    } else {
        value
    }
}

/// `CommandStringOrVariable`: the text of the command, or a string variable of the Maniac patch.
pub fn command_string_or_variable<'a>(
    game: &'a Game,
    com: &Command<'a>,
    mode_index: usize,
    value_index: usize,
) -> &'a str {
    string_or_variable(game, com, mode_index, value_index, |mode| mode)
}

/// `CommandStringOrVariableBitfield`: the mode is one digit of a hexadecimal number.
pub fn command_string_or_variable_bitfield<'a>(
    game: &'a Game,
    com: &Command<'a>,
    mode_index: usize,
    shift: u32,
    value_index: usize,
) -> &'a str {
    string_or_variable(game, com, mode_index, value_index, |mode| {
        (mode >> (shift * 4)) & 0xF
    })
}

fn string_or_variable<'a>(
    game: &'a Game,
    com: &Command<'a>,
    mode_index: usize,
    value_index: usize,
    mode: impl Fn(i32) -> i32,
) -> &'a str {
    if game.env.is_patch_maniac() && com.param_count() > mode_index.max(value_index) {
        let (mode, value) = (mode(com.param(mode_index)), com.param(value_index));
        return (game.strings).get_with_mode(com.string, mode, value, &game.variables);
    }
    com.string
}

/// `CheckOperator`
pub fn check_operator(left: i32, right: i32, operator: i32) -> bool {
    match operator {
        0 => left == right,
        1 => left >= right,
        2 => left <= right,
        3 => left > right,
        4 => left < right,
        5 => left != right,
        _ => false,
    }
}

/// Reads the move commands that `Move event` has as parameters. The end of the parameters
/// inside of a command gives zeros, where the original reads on.
pub struct MoveDecoder<'a> {
    parameters: &'a [i32],
    encoding: crate::text::Encoding,
}

impl<'a> MoveDecoder<'a> {
    pub fn new(parameters: &'a [i32], encoding: crate::text::Encoding) -> Self {
        Self {
            parameters,
            encoding,
        }
    }

    fn next_number(&mut self) -> Option<i32> {
        let (first, rest) = self.parameters.split_first()?;
        self.parameters = rest;
        Some(*first)
    }

    /// `DecodeInt`: 7 bits for each parameter.
    fn int(&mut self) -> i32 {
        let mut value = 0i32;
        while let Some(part) = self.next_number() {
            value = value << 7 | part & 0x7F;
            if part & 0x80 == 0 {
                break;
            }
        }
        value
    }

    /// `DecodeString`
    fn string(&mut self) -> String {
        let count = usize::try_from(self.int()).unwrap_or(0);
        let (text, rest) = self.parameters.split_at(count.min(self.parameters.len()));
        self.parameters = rest;
        let bytes: Vec<u8> = text.iter().map(|byte| *byte as u8).collect();
        self.encoding.decode(&bytes)
    }
}

impl Iterator for MoveDecoder<'_> {
    type Item = MoveCommand;

    /// `DecodeMove`
    fn next(&mut self) -> Option<MoveCommand> {
        let mut command = MoveCommand {
            command_id: self.next_number()?,
            ..Default::default()
        };
        match command.command_id {
            MoveCommand::SWITCH_ON | MoveCommand::SWITCH_OFF => command.parameter_a = self.int(),
            MoveCommand::CHANGE_GRAPHIC => {
                command.parameter_string = self.string();
                command.parameter_a = self.int();
            }
            MoveCommand::PLAY_SOUND_EFFECT => {
                command.parameter_string = self.string();
                command.parameter_a = self.int();
                command.parameter_b = self.int();
                command.parameter_c = self.int();
            }
            _ => {}
        }
        Some(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Encoding;

    #[test]
    fn move_commands_are_decoded() {
        let encoding = Encoding::for_name("1252").unwrap();
        let parameters = [32, 0x81, 0x02, 34, 2, 72, 105, 3, 1];
        let commands: Vec<_> = MoveDecoder::new(&parameters, encoding).collect();
        assert_eq!(commands.len(), 3);
        assert_eq!(commands[0].parameter_a, 130);
        assert_eq!(commands[1].parameter_string, "Hi");
        assert_eq!(commands[1].parameter_a, 3);
        assert_eq!(commands[2].command_id, MoveCommand::MOVE_RIGHT);
        // The text is longer than the parameters
        assert_eq!(MoveDecoder::new(&[35, 90, 65], encoding).count(), 1);
    }
}
