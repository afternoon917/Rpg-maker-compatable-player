//! Commands that only EasyRPG has: `src/game_interpreter.cpp` and `src/game_interpreter_map.cpp`.

use super::command::Command;
use super::copy_active_flags;
use super::shared::{command_string_or_variable, value_or_variable};
use crate::engine::async_op::AsyncOp;
use crate::engine::character::{self, CHAR_THIS_EVENT};
use crate::engine::game::{Game, InterpreterId};
use crate::engine::pathfinder::{self, Search};
use crate::engine::variables::Op;
use crate::engine::{interpreter, player};

/// `CommandEasyRpgSetInterpreterFlag`: turns a patch on or off until this event ends.
pub fn command_easyrpg_set_interpreter_flag(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.has_easyrpg_extensions() {
        return true;
    }
    let is_on = value_or_variable(game, com.param(0), com.param(1)) != 0;
    let number = match com.string.to_ascii_lowercase().as_str() {
        "" if com.param_count() > 2 => com.param(2),
        "destiny" => 1,
        "dynrpg" => 2,
        "maniac" => 3,
        "common-this" => 4,
        "pic-unlock" => 5,
        "key-patch" => 6,
        "rpg2k3-cmds" | "rpg2k3-commands" => 7,
        "rpg2k-battle" => 8,
        _ => 0,
    };

    let flags = &mut game.interpreter_mut(id).state.easyrpg_runtime_flags;
    if !flags.conf_override_active {
        // Those of an earlier run of the event
        *flags = Default::default();
    }
    let (on, off) = match number {
        1 => (&mut flags.patch_destiny_on, &mut flags.patch_destiny_off),
        2 => (&mut flags.patch_dynrpg_on, &mut flags.patch_dynrpg_off),
        3 => (&mut flags.patch_maniac_on, &mut flags.patch_maniac_off),
        4 => (
            &mut flags.patch_common_this_event_on,
            &mut flags.patch_common_this_event_off,
        ),
        5 => (
            &mut flags.patch_unlock_pics_on,
            &mut flags.patch_unlock_pics_off,
        ),
        6 => (&mut flags.patch_keypatch_on, &mut flags.patch_keypatch_off),
        7 => (
            &mut flags.patch_rpg2k3_cmds_on,
            &mut flags.patch_rpg2k3_cmds_off,
        ),
        8 => (
            &mut flags.use_rpg2k_battle_system_on,
            &mut flags.use_rpg2k_battle_system_off,
        ),
        _ => return true,
    };
    // The other one stays as it was. If both are set, the patch is on
    *if is_on { on } else { off } = true;
    flags.conf_override_active = true;
    copy_active_flags(game, id);
    true
}

/// `CommandEasyRpgCloneMapEvent`. The list of events changes between two frames.
pub fn command_easyrpg_clone_map_event(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.has_easyrpg_extensions() {
        return true;
    }
    let map_id = match value_or_variable(game, com.param(0), com.param(1)) {
        0 => game.map_id(),
        map_id => map_id,
    };
    let [source, x, y, target] =
        [2, 4, 6, 8].map(|index| value_or_variable(game, com.param(index), com.param(index + 1)));
    let name = command_string_or_variable(game, com, 10, 11).to_owned();
    game.interpreter_mut(id).async_op = Some(AsyncOp::CloneMapEvent {
        map_id,
        source,
        x,
        y,
        target,
        name,
    });
    true
}

/// `CommandEasyRpgDestroyMapEvent`
pub fn command_easyrpg_destroy_map_event(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.has_easyrpg_extensions() {
        return true;
    }
    let target = match value_or_variable(game, com.param(0), com.param(1)) {
        0 | CHAR_THIS_EVENT => interpreter::this_event_id(game, id),
        target => target,
    };
    game.interpreter_mut(id).async_op = Some(AsyncOp::DestroyMapEvent { target });
    true
}

/// `CommandEasyRpgTriggerEventAt`
pub fn command_easyrpg_trigger_event_at(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.has_easyrpg_extensions() {
        return true;
    }
    let x = value_or_variable(game, com.param(0), com.param(1));
    let y = value_or_variable(game, com.param(2), com.param(3));
    // Older games do not have the flags
    let face_player = com.param_count() <= 4 || com.param(4) & 1 != 0;
    let frame = game.interpreter(id).frame();
    let by_decision_key = frame.is_some_and(|frame| frame.data.triggered_by_decision_key);
    player::trigger_event_at(game, x, y, by_decision_key, face_player);
    true
}

/// `CommandEasyRpgWaitForSingleMovement`: waits until a character has gone its route, or until it
/// was blocked too often.
pub fn command_easyrpg_wait_for_single_movement(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.has_easyrpg_extensions() {
        return true;
    }
    let state = &game.interpreter(id).state;
    // What was meant when the command began stays while it waits
    let values = if state.easyrpg_active {
        [0, 1, 2].map(|index| state.easyrpg_parameters.get(index).copied().unwrap_or(0))
    } else {
        [0, 2, 4].map(|index| value_or_variable(game, com.param(index), com.param(index + 1)))
    };
    let state = &mut game.interpreter_mut(id).state;
    state.easyrpg_parameters = values.to_vec();
    state.easyrpg_active = false;

    let [event_id, failure_limit, output_var] = values;
    let origin = "EasyRpgWaitForSingleMovement";
    let Some(character) = interpreter::get_character(game, id, event_id, origin) else {
        return true;
    };
    let base = game.character(character);
    let has_arrived = !base.move_route_overwrite || base.move_route_finished;
    if !has_arrived {
        if failure_limit == 0 || base.easyrpg_move_failure_count < failure_limit {
            game.interpreter_mut(id).state.easyrpg_active = true;
            return false;
        }
        character::cancel_move_route(game, character);
    }
    if output_var > 0 {
        game.variables.op(output_var, Op::Set, has_arrived.into());
        game.map.set_need_refresh(true);
    }
    true
}

/// `CommandEasyRpgPathfinder`: gives a character a route to a tile.
///
/// The parameters are five values (event, column, row, number of tiles to look at, length of the
/// route), flags, and the events that are no obstacles: either their number and IDs, or the
/// variable with their number, behind which their IDs are. The last value is the frequency.
pub fn command_easyrpg_pathfinder(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.has_easyrpg_extensions() {
        return true;
    }
    let [event_id, x, y, search_max, steps_max] = [0, 2, 4, 6, 8]
        .map(|index| value_or_variable(game, com.param(index), com.param(index + 1)));
    let flags = com.param(10);

    let mut next: i32 = 13;
    let ignored_events = if com.param(11) == 0 {
        next = next.wrapping_add(com.param(12));
        // The original reads outside of the parameters if there are not so many
        let last = usize::try_from(next).unwrap_or(0).min(com.param_count());
        com.params(13..last.max(13)).to_vec()
    } else {
        let var = value_or_variable(game, com.param(11), com.param(12));
        let count = game.variables.get(var);
        game.variables
            .range_mut(var.wrapping_add(1), count)
            .to_vec()
    };
    let next = usize::try_from(next).unwrap_or(usize::MAX - 1);
    let frequency = match com.param_count() > next + 1 {
        true => value_or_variable(game, com.param(next), com.param(next + 1)),
        false => 3,
    };

    let Some(character) = interpreter::get_character(game, id, event_id, "EasyRpgPathFinder")
    else {
        return true;
    };
    if game.character(character).is_moving() {
        let (waits, skips) = (flags & 1 != 0, flags & 8 != 0);
        if waits || skips {
            return !waits;
        }
    }
    let search = Search {
        destination: (x, y),
        steps_max,
        search_max,
        allow_diagonal: flags & 2 != 0,
        debug_print: flags & 4 != 0,
        skip_when_failed: flags & 16 != 0,
        ignored_events,
        frequency,
    };
    pathfinder::calculate_move_route(game, character, &search);
    true
}
