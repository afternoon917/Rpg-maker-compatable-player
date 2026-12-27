//! Commands that change switches and variables.

use super::command::Command;
use super::shared::*;
use super::{control_variables, on_variable_changed, on_variable_range_changed};
use crate::engine::game::{Game, InterpreterId};
use crate::engine::variables::Op;
use crate::engine::{maniac_patch, output};

/// `CommandControlSwitches`
pub fn command_control_switches(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let Some((first, last)) = decode_target_evaluation_mode(game, id, com, Default::default())
    else {
        output::warning(format_args!(
            "ControlSwitches: Unsupported target evaluation mode {}",
            com.param(0)
        ));
        return true;
    };
    let switches = &mut game.switches;
    match com.param(3) {
        mode @ (0 | 1) if first == last => {
            switches.set(first, mode == 0);
        }
        mode @ (0 | 1) => switches.set_range(first, last, mode == 0),
        2 if first == last => {
            switches.flip(first);
        }
        2 => switches.flip_range(first, last),
        mode => output::debug(format_args!("ControlSwitch: Unknown mode {mode}")),
    }
    if first == last {
        game.map.set_need_refresh_for_switch_change(first);
    } else {
        game.map.set_need_refresh(true);
    }
    true
}

/// `CommandControlVariables`
pub fn command_control_variables(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    const OPERATIONS: [Op; 11] = [
        Op::Set,
        Op::Add,
        Op::Sub,
        Op::Mult,
        Op::Div,
        Op::Mod,
        Op::BitOr,
        Op::BitAnd,
        Op::BitXor,
        Op::ShiftLeft,
        Op::ShiftRight,
    ];
    let maniac = game.env.is_patch_maniac();
    let operand = com.param(4);

    // The value is read before the target, and a random number is drawn for ranges too
    let Some(value) = operand_value(game, id, com) else {
        return true;
    };

    let support = TargetSupport {
        range_indirect: true,
        expressions: true,
    };
    let Some((first, last)) = decode_target_evaluation_mode(game, id, com, support) else {
        output::warning(format_args!(
            "ControlVariables: Unsupported target evaluation mode {}",
            com.param(0)
        ));
        return true;
    };
    let operation = com.param(3);
    if operation >= 6 && !maniac {
        output::warning(format_args!(
            "ControlVariables: Unsupported operation {operation}"
        ));
        return true;
    }
    // Other numbers do nothing but refresh
    let op = usize::try_from(operation)
        .ok()
        .and_then(|operation| OPERATIONS.get(operation).copied());

    if first == last {
        if let Some(op) = op {
            game.variables.op(first, op, value);
        }
        game.map.set_need_refresh_for_var_change(first);
        on_variable_changed(game, first);
        return true;
    }
    if let Some(op) = op {
        let variables = &mut game.variables;
        match operand {
            1 => variables.op_range_variable(first, last, op, com.param(5)),
            2 => variables.op_range_indirect(first, last, op, com.param(5)),
            3 => {
                let (a, b) = (com.param(5), com.param(6));
                variables.op_range_random(first, last, op, (a.min(b), a.max(b)), &mut game.rand);
            }
            _ => variables.op_range(first, last, op, value),
        }
    }
    game.map.set_need_refresh(true);
    on_variable_range_changed(game, first, last);
    true
}

/// The value that `Control variables` works with. `None` if the kind is not supported.
fn operand_value(game: &mut Game, id: InterpreterId, com: &Command) -> Option<i32> {
    let maniac = game.env.is_patch_maniac();
    let operand = com.param(4);
    Some(match operand {
        0 => com.param(5),
        1 => game.variables.get(com.param(5)),
        2 => game.variables.get_indirect(com.param(5)),
        3 => {
            let (mut first, mut second) = (com.param(5), com.param(6));
            if maniac && com.param_count() >= 8 {
                first = value_or_variable_digit(game, com.param(7), 0, first);
                second = value_or_variable_digit(game, com.param(7), 1, second);
            }
            control_variables::random(game, first, second)
        }
        4..=6 | 8 | 9 if operand < 9 || maniac => {
            let mut of = com.param(5);
            if maniac && com.param_count() >= 8 {
                of = value_or_variable(game, com.param(7), of);
            }
            let op = com.param(6);
            match operand {
                4 => control_variables::item(game, op, of),
                5 => control_variables::actor(game, op, of),
                6 => control_variables::event(game, id, op, of),
                8 => control_variables::enemy(game, op, of),
                _ => control_variables::party(game, op, of),
            }
        }
        7 => control_variables::other(game, com.param(5)),
        10..=25 if maniac => maniac_value(game, id, com),
        _ => {
            output::warning(format_args!(
                "ControlVariables: Unsupported operand {operand}"
            ));
            return None;
        }
    })
}

/// The kinds of values that the Maniac patch adds
fn maniac_value(game: &mut Game, id: InterpreterId, com: &Command) -> i32 {
    use control_variables as of;

    // The kinds of up to four numbers are in one parameter
    let value = |modes: usize, digit: u32, index: usize| {
        value_or_variable_digit(game, com.param(modes), digit, com.param(index))
    };
    match com.param(4) {
        10 => {
            let switch_id = match com.param(6) {
                0 => com.param(5),
                _ => game.variables.get(com.param(5)),
            };
            game.switches.get(switch_id).into()
        }
        11 => of::pow(value(7, 0, 5), value(7, 1, 6)),
        12 => of::sqrt(value(7, 0, 5), com.param(6)),
        13 => {
            // The original puts it into a `float` on the way
            let factor = of::to_int(f64::from(com.param(6) as f32));
            of::sin(value(7, 0, 5), value(7, 1, 8), factor)
        }
        14 => of::cos(value(7, 0, 5), value(7, 1, 8), com.param(6)),
        15 => of::atan2(value(8, 0, 5), value(8, 1, 6), com.param(7)),
        16 => value(7, 0, 5).min(value(7, 1, 6)),
        17 => value(7, 0, 5).max(value(7, 1, 6)),
        18 => value(6, 0, 5).wrapping_abs(),
        19 => of::binary(com.param(5), value(8, 0, 6), value(8, 1, 7)),
        20 => match check_operator(value(10, 0, 6), value(10, 1, 7), com.param(5)) {
            true => value(10, 2, 8),
            false => value(10, 3, 9),
        },
        21 => maniac_patch::parse_expression(game, id, com.sized_params(5)),
        22 => {
            let [from, to, part, whole] = [0, 1, 2, 3].map(|at| value(5, at, 6 + at as usize));
            of::lerp(from, to, part, whole)
        }
        kind => {
            let (first, length) = (value(5, 0, 6), value(5, 1, 7));
            match kind {
                23 => of::array_sum(game, first, length),
                24 => of::array_min(game, first, length),
                _ => of::array_max(game, first, length),
            }
        }
    }
}
