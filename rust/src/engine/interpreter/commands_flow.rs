//! Commands that change where the interpreter goes on.

use super::command::Command;
use super::shared::*;
use super::{
    EventType, ExecutionType, SUBCOMMAND_SENTINEL, command_option_generic, get_character,
    has_character, push, push_common_event, resolve_command, resolved_place,
    skip_to_next_conditional, this_event_id,
};
use crate::engine::actors::Actor;
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::party::equipped_item_count;
use crate::engine::scene::SceneRequest;
use crate::engine::variables::Op;
use crate::engine::vehicle::VehicleType;
use crate::engine::{
    destiny, dynrpg, maniac_patch, message, output, runtime_patches, scene, system,
};
use crate::lcf::{EventCommand, SaveSystem};

/// `eOptionBranchElse`
const OPTION_BRANCH_ELSE: u8 = 1;

/// `CommandWait`
pub fn command_wait(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let maniac = game.env.is_patch_maniac();
    let wait_type = com.param(1);
    if com.param_count() <= 1
        || (!maniac && !game.env.is_rpg2k3_commands())
        || (!maniac && wait_type == 0)
    {
        game.interpreter_mut(id).setup_wait(com.param(0));
        return true;
    }
    if maniac && wait_type != 1 {
        let duration = value_or_variable(game, com.param(2), com.param(0));
        let interpreter = game.interpreter_mut(id);
        if wait_type == 256 {
            interpreter.setup_wait_frames(duration);
        } else {
            interpreter.setup_wait(duration);
        }
        return true;
    }

    if message::is_message_active(game) {
        return false;
    }
    // Waits from the next frame on, so that a key pressed before does not count
    let interpreter = game.interpreter_mut(id);
    interpreter.state.wait_key_enter = true;
    interpreter.go_behind_command();
    false
}

/// `CommandEndEventProcessing`; the BetterAEP patch can make it a continue or an exit.
pub fn command_end_event_processing(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    let variable = game.env.config.patch_better_aep;
    if variable != 0 {
        match game.variables.get(variable) {
            1 => {
                scene::set_requested_scene(game, SceneRequest::Load);
                return true;
            }
            2 => {
                game.interpreter_mut(id).async_op = Some(AsyncOp::ExitGame);
                return true;
            }
            _ => {}
        }
    }
    game.interpreter_mut(id).end_event_processing();
    true
}

/// `CommandComment`: scripts of DynRPG and Destiny
pub fn command_comment(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if (game.env.is_patch_dynrpg() || game.env.has_easyrpg_extensions())
        && let Some(goes_on) = handle_dynrpg_script(game, id, com)
    {
        return goes_on;
    }
    if game.env.is_patch_destiny() && com.string.starts_with('$') {
        return destiny::main(game, id);
    }
    true
}

/// `HandleDynRpgScript`: `None` if the comment is none.
fn handle_dynrpg_script(game: &mut Game, id: InterpreterId, com: &Command) -> Option<bool> {
    let is_dynrpg = game.env.is_patch_dynrpg();
    // For DynRPG the other lines of a comment belong to its first one, also those with `@`
    if !com.string.starts_with('@') || (is_dynrpg && com.code == EventCommand::COMMENT_2) {
        return None;
    }
    if !is_dynrpg && !com.string.starts_with("@easyrpg_") {
        return None;
    }
    // Everything up to another command or comment
    let mut script = com.string.to_owned();
    let frame = game.interpreter(id).frame()?;
    let behind = frame.data.current_command.max(0) as usize + 1;
    let commands = frame.commands.clone();
    for command in commands.iter().skip(behind) {
        let command = match resolve_command(game, id, command) {
            true => &game.interpreter(id).resolved_command,
            false => command,
        };
        if command.code != EventCommand::COMMENT_2 {
            break;
        }
        if is_dynrpg {
            script.push_str("\r\n");
        } else if command.string.is_empty() || command.string.starts_with('@') {
            break;
        }
        script.push_str(&command.string);
    }
    Some(dynrpg::invoke(game, id, &script))
}

/// `CommandConditionalBranch`
pub fn command_conditional_branch(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = [EventCommand::ELSE_BRANCH, EventCommand::END_BRANCH];
    let result = match com.param(0) {
        // An unknown vehicle leaves the branch as it was
        7 => match VehicleType::from_number(com.param(1).wrapping_add(1)) {
            Some(which) => game.player.vehicle_type() == Some(which),
            None => {
                output::warning(format_args!(
                    "ConditionalBranch: Invalid vehicle ID {}",
                    com.param(1).wrapping_add(1)
                ));
                return true;
            }
        },
        5 => {
            let mut actor_id = com.param(1);
            if game.env.is_patch_maniac() {
                actor_id = value_or_variable(game, com.param(4), actor_id);
            }
            let Some(actor) = game.actors.get(actor_id) else {
                output::warning(format_args!(
                    "ConditionalBranch: Invalid actor ID {actor_id}"
                ));
                // Sic, unlike below this is noted before the commands behind it are looked at
                let interpreter = game.interpreter_mut(id);
                interpreter.set_subcommand_index(com.indent, OPTION_BRANCH_ELSE);
                skip_to_next_conditional(game, id, &next, com.indent);
                return true;
            };
            let result = is_actor_condition_met(game, actor_id, actor, com);
            if com.param(2) == 0 {
                runtime_patches::store_actor_position(game, actor_id);
            }
            result
        }
        _ => is_condition_met(game, id, com),
    };
    let mut option = SUBCOMMAND_SENTINEL;
    if !result {
        option = OPTION_BRANCH_ELSE;
        skip_to_next_conditional(game, id, &next, com.indent);
    }
    let indent = com.reread(game, id).indent;
    let interpreter = game.interpreter_mut(id);
    interpreter.set_subcommand_index(indent, option);
    true
}

fn is_condition_met(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let env = &game.env;
    let maniac = env.is_patch_maniac();
    let (switches, variables, party) = (&game.switches, &game.variables, &game.party);
    // The Maniac patch can take the number of an item, actor or character from a variable
    let named = |mode_index| match maniac {
        true => value_or_variable(game, com.param(mode_index), com.param(1)),
        false => com.param(1),
    };
    let timer = |which| match com.param(2) {
        0 => party.timer_seconds(which) >= com.param(1),
        1 => party.timer_seconds(which) <= com.param(1),
        _ => false,
    };
    match com.param(0) {
        0 => switches.get(com.param(1)) == (com.param(2) == 0),
        1 => {
            let left = variables.get(com.param(1));
            let right = value_or_variable(game, com.param(2), com.param(3));
            check_operator(left, right, com.param(4))
        }
        2 => timer(0),
        3 if com.param(2) == 0 => party.data.gold >= com.param(1),
        3 => party.data.gold <= com.param(1),
        4 => {
            let item_id = named(3);
            let count = party.item_count(item_id) + equipped_item_count(game, item_id);
            if com.param(2) == 0 {
                count > 0
            } else {
                count == 0
            }
        }
        6 => {
            let character_id = named(3);
            if maniac && com.param(4) == 1 {
                return has_character(game, id, character_id, "ConditionalBranch");
            }
            let character = get_character(game, id, character_id, "ConditionalBranch");
            character.is_some_and(|character| game.character(character).facing == com.param(2))
        }
        8 => {
            let frame = game.interpreter(id).frame();
            frame.is_some_and(|frame| frame.data.triggered_by_decision_key)
        }
        9 => system::bgm_played_once(game),
        10 => env.is_rpg2k3_commands() && timer(1),
        // Since RPG Maker 2003 1.11
        11 if env.is_rpg2k3e_commands() => match com.param(1) {
            0 => game.files.save.has_savegame(),
            1 => env.debug_flag,
            2 => system::atb_mode(game) == SaveSystem::ATB_MODE_ATB_WAIT,
            3 => game.player_settings.is_fullscreen(),
            _ => false,
        },
        13 if maniac => switches.get(variables.get(com.param(1))) == (com.param(2) == 0),
        14 if maniac => {
            let left = variables.get_indirect(com.param(1));
            let right = value_or_variable(game, com.param(2), com.param(3));
            check_operator(left, right, com.param(4))
        }
        12 if maniac => match com.param(1) {
            0 => game.system.is_loaded_this_frame(),
            // There is a gamepad, the window is in front, and files can be written
            1..=3 => true,
            operation => {
                output::warning(format_args!(
                    "ConditionalBranch Maniac: Unknown Op {operation}"
                ));
                false
            }
        },
        15 if maniac => {
            // The text of the command can only be on the right side
            let modes = com.param(1);
            let string = |mode, index| {
                let arg = com.param(index);
                (game.strings).get_with_mode(com.string, mode, arg, variables)
            };
            let left = string((modes & 0xF) + 1, 2);
            let right = string((modes >> 4) & 0xF, 3);
            let ignore_case = (com.param(4) >> 8) & 1 != 0;
            maniac_patch::check_string(left, right, com.param(4) & 3, ignore_case)
        }
        // The original has expressions without the patch, too
        16 => maniac_patch::parse_expression(game, id, com.params(6..usize::MAX)) != 0,
        11..=15 => false,
        branch => {
            output::warning(format_args!(
                "ConditionalBranch: Branch {branch} unsupported"
            ));
            false
        }
    }
}

fn is_actor_condition_met(game: &Game, actor_id: i32, actor: &Actor, com: &Command) -> bool {
    let env = &game.env;
    let value = com.param(3);
    match com.param(2) {
        0 => game.party.is_actor_in_party(actor_id),
        1 => actor.name(env) == com.string,
        2 => actor.data.level >= value,
        3 => actor.data.current_hp >= value,
        4 => actor.is_skill_learned(value),
        5 => (1..=5).any(|slot| actor.equipment_id(env, slot) == value),
        6 => actor.has_state(value),
        _ => false,
    }
}

/// `CommandElseBranch`
pub fn command_else_branch(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    command_option_generic(
        game,
        id,
        com.indent,
        OPTION_BRANCH_ELSE.into(),
        &[EventCommand::END_BRANCH],
    )
}

/// `CommandEndBranch`
pub fn command_end_branch(_game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    true
}

/// `CommandJumpToLabel`
pub fn command_jump_to_label(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let Some(commands) = game.interpreter(id).frame().map(|f| f.commands.clone()) else {
        return true;
    };
    let mut label = commands.find_label(com.param(0));
    if game.env.is_patch_maniac() {
        // A `Call command` before it can be the same label
        let before = label.map_or(commands.len(), |index| index as usize);
        let called = commands[..before].iter().position(|command| {
            resolve_command(game, id, command) && {
                let resolved = &game.interpreter(id).resolved_command;
                resolved.code == EventCommand::LABEL
                    && resolved.parameters.first() == Some(&com.param(0))
            }
        });
        label = called.map(|index| index as i32).or(label);
    }
    if let Some(index) = label {
        game.interpreter_mut(id).set_index(index);
    }
    true
}

/// Whether a loop has a condition of the Maniac patch
fn is_maniac_loop(game: &Game, com: &Command) -> bool {
    game.env.is_patch_maniac() && com.param_count() >= 5 && com.param(0) != 0
}

/// The two numbers in the parameters of a loop
fn loop_arguments(game: &Game, com: &Command) -> (i32, i32) {
    let argument =
        |digit, index| value_or_variable_digit(game, com.param(1), digit, com.param(index));
    (argument(0, 2), argument(1, 3))
}

/// `ManiacCheckContinueLoop`
fn goes_loop_on(com: &Command, (value, end): (i32, i32)) -> bool {
    match com.param(0) {
        // A number of times, counting up
        1 | 2 => value <= end,
        // Counting down
        3 => value >= end,
        // While, do while
        4 | 5 => check_operator(value, end, com.param(1) >> 8),
        _ => false,
    }
}

/// The counters of the loops around the command that runs, two numbers for each level: where it
/// is and where it ends.
fn resize_loop_info(game: &mut Game, id: InterpreterId, size: usize) -> &mut [i32] {
    let Some(frame) = game.interpreter_mut(id).frame_mut() else {
        return &mut [];
    };
    frame.data.maniac_loop_info.resize(size, 0);
    frame.data.maniac_loop_info_size = size as i32 / 2;
    &mut frame.data.maniac_loop_info
}

/// Where the counter of a loop is in `maniac_loop_info`. A real event has less than 100 levels;
/// the original asks for any size and crashes with a negative one.
fn loop_offset(com: &Command) -> Option<usize> {
    let indent = usize::try_from(com.indent).ok().filter(|n| *n < 0x100000)?;
    Some(indent * 2)
}

/// Writes the counter of a loop into the variable that the command names. The original does not
/// tell the patches that watch variables.
fn set_loop_variable(game: &mut Game, variable_id: i32, value: i32) {
    if variable_id > 0 {
        game.variables.op(variable_id, Op::Set, value);
        game.map.set_need_refresh_for_var_change(variable_id);
    }
}

/// `CommandLoop`
pub fn command_loop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !is_maniac_loop(game, com) {
        return true;
    }
    let kind = com.param(0);
    let (first, last) = loop_arguments(game, com);
    let mut range = match kind {
        1 => (0, first.wrapping_sub(1)),
        2 | 3 => (first, last),
        _ => (0, 0),
    };
    let counter = range.0;
    if let Some(offset) = loop_offset(com) {
        let info = resize_loop_info(game, id, offset + 2);
        if let Some(own) = info.get_mut(offset..) {
            own.copy_from_slice(&[range.0, range.1]);
        }
    }
    if kind == 4 {
        range = loop_arguments(game, com);
    }
    if kind != 5 && !goes_loop_on(com, range) {
        skip_to_next_conditional(game, id, &[EventCommand::END_LOOP], com.indent);
        game.interpreter_mut(id).go_behind_command();
        if !(1..=5).contains(&kind) {
            return true;
        }
    }
    // The original reads behind the end if the last command that it has found is shorter.
    let variable_id = com.reread(game, id).param(4);
    set_loop_variable(game, variable_id, counter);
    true
}

/// `CommandBreakLoop`
pub fn command_break_loop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if game.env.is_patch_maniac() {
        let frame = game.interpreter(id).frame();
        let own = frame.and_then(|frame| {
            let index = usize::try_from(frame.data.current_command).ok()?;
            frame.commands.get(index).cloned()
        });
        // If this comes from a `Call command`, it is asked a second time what it stands for
        let indent = own.map_or(com.indent, |own| resolved_place(game, id, &own).1);
        skip_to_next_conditional(game, id, &[EventCommand::END_LOOP], indent.wrapping_sub(1));
        game.interpreter_mut(id).go_behind_command();
        return true;
    }
    // RPG_RT goes behind the next end of any loop, also of one inside or beside this one.
    // Without one the event ends
    if let Some(frame) = game.interpreter_mut(id).frame_mut() {
        let start = usize::try_from(frame.data.current_command).unwrap_or(0) + 1;
        let mut rest = frame.commands.iter().skip(start);
        let end = rest.position(|command| command.code == EventCommand::END_LOOP);
        let index = end.map_or(frame.commands.len(), |end| start + end + 1);
        frame.data.current_command = index as i32;
    }
    true
}

/// `CommandEndLoop`
pub fn command_end_loop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if is_maniac_loop(game, com) && !count_loop(game, id, com) {
        game.interpreter_mut(id).go_behind_command();
        return true;
    }
    let Some(frame) = game.interpreter(id).frame() else {
        return true;
    };
    let commands = frame.commands.clone();
    let end = usize::try_from(frame.data.current_command).map_or(0, |end| end + 1);
    // Not `take`: backwards it is slow, and this runs with every turn of a loop
    let before = &commands[..end.min(commands.len())];
    for (index, command) in before.iter().enumerate().rev() {
        let (code, indent) = resolved_place(game, id, command);
        if indent < com.indent {
            return false;
        }
        if indent == com.indent && code == EventCommand::LOOP {
            game.interpreter_mut(id).set_index(index as i32);
            break;
        }
    }
    game.interpreter_mut(id).go_behind_command();
    true
}

/// The end of a loop with a condition: false if it does not run again.
fn count_loop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let Some(offset) = loop_offset(com) else {
        return false;
    };
    let kind = com.param(0);
    let frame = game.interpreter(id).frame();
    let size = frame.map_or(0, |frame| frame.data.maniac_loop_info.len());
    // Twice as much as the loop has asked for at its start
    let info = resize_loop_info(game, id, size.max((offset + 1) * 2));
    let Some([value, end]) = info.get_mut(offset..offset + 2) else {
        return false;
    };
    match kind {
        1 | 2 | 4 | 5 => *value = value.wrapping_add(1),
        3 => *value = value.wrapping_sub(1),
        _ => return false,
    }
    let range = (*value, *end);
    let counter = range.0;
    let range = if kind >= 4 {
        loop_arguments(game, com)
    } else {
        range
    };
    if !goes_loop_on(com, range) {
        resize_loop_info(game, id, offset);
        return false;
    }
    set_loop_variable(game, com.param(4), counter);
    true
}

/// `CommandEraseEvent`
pub fn command_erase_event(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let (mut event_id, mut active) = (0, false);
    if game.env.is_patch_maniac() && com.param_count() >= 3 {
        event_id = value_or_variable_digit(game, com.param(0), 1, com.param(2));
        active = com.param(1) != 0;
    }
    if event_id == 0 {
        event_id = this_event_id(game, id);
    }
    // A common event is not on the map
    if event_id == 0 {
        return true;
    }
    if let Some(index) = game.event_index(event_id) {
        game.character_mut(CharId::Event(index)).active = active;
        let interpreter = game.interpreter_mut(id);
        if !interpreter.main_flag {
            // A parallel event stops at once. If it was called by another one, that goes
            // on in the next frame after this command.
            interpreter.go_behind_command();
            return false;
        }
    }
    true
}

/// `CommandCallEvent`
pub fn command_call_event(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let maniac = game.env.is_patch_maniac();
    let variable = |index| game.variables.get(com.param(index));
    let common = match com.param(0) {
        0 => Some(com.param(1)),
        3 if maniac => Some(variable(1)),
        4 if maniac => Some(game.variables.get_indirect(com.param(1))),
        1 | 2 => None,
        _ => return true,
    };
    if let Some(event_id) = common {
        match usize::try_from(event_id.wrapping_sub(1)) {
            Ok(index) if index < game.map.common_events.len() => {
                push_common_event(game, id, index, ExecutionType::Call);
            }
            _ => output::warning(format_args!(
                "CallEvent: Can't call invalid common event {event_id}"
            )),
        }
        return true;
    }

    let (event_id, page_number) = match com.param(0) {
        1 => (com.param(1), com.param(2)),
        _ => (variable(1), variable(2)),
    };
    let Some(CharId::Event(index)) = get_character(game, id, event_id, "CallEvent") else {
        output::warning(format_args!(
            "CallEvent: Can't call non-existent event {event_id}"
        ));
        return true;
    };
    let event = game.event(index);
    let Some(page) = event.page(page_number) else {
        output::warning(format_args!(
            "CallEvent: Can't call non-existent page {page_number} of event {event_id}"
        ));
        return true;
    };
    let (commands, page_id, event_id) = (page.commands.clone(), page.data.id, event.data.id);
    let source = (ExecutionType::Call, EventType::MapEvent);
    push(game, id, source, commands, event_id, page_id);
    true
}
