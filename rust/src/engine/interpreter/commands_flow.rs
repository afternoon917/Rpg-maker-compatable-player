//! Commands that change where the interpreter goes on.

use super::command::Command;
use super::control_variables::equipment;
pub use super::key_input::command_key_input_proc;
use super::shared::*;
use super::{
    EventType, ExecutionType, SUBCOMMAND_SENTINEL, get_character, push, push_common_event,
    this_event_id,
};
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::party::equipped_item_count;
use crate::engine::scene::{SceneKind, SceneRequest};
use crate::engine::vehicle::VehicleType;
use crate::engine::{message, output, scene};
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
    interpreter.set_index(interpreter.index() + 1);
    false
}

/// `CommandEndEventProcessing`; the BetterAEP patch can make it a continue or an exit.
pub fn command_end_event_processing(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    let variable = game.env.config.patch_better_aep;
    if variable != 0 {
        match game.variables.get(variable) {
            1 => {
                scene::set_requested_scene(game, SceneRequest::new(SceneKind::Load));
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

/// `CommandComment`. M6 runs the scripts of DynRPG and Destiny here, until then they are reported.
pub fn command_comment(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let env = &game.env;
    let is_script = match com.string.as_bytes().first() {
        // More lines of a comment belong to its first one
        Some(b'@') if env.is_patch_dynrpg() => com.code == EventCommand::COMMENT,
        Some(b'@') => env.has_easyrpg_extensions() && com.string.starts_with("@easyrpg_"),
        Some(b'$') => env.is_patch_destiny(),
        _ => false,
    };
    if is_script {
        game.command_missing(com.code);
    }
    true
}

/// `CommandConditionalBranch`
pub fn command_conditional_branch(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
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
        _ => is_condition_met(game, id, com),
    };
    let interpreter = game.interpreter_mut(id);
    let mut option = SUBCOMMAND_SENTINEL;
    if !result {
        option = OPTION_BRANCH_ELSE;
        let next = [EventCommand::ELSE_BRANCH, EventCommand::END_BRANCH];
        interpreter.skip_to_next_conditional(&next, com.indent);
    }
    interpreter.set_subcommand_index(com.indent, option);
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
        5 => {
            let actor_id = named(4);
            is_actor_condition_met(game, actor_id, com)
        }
        6 => {
            let character_id = named(3);
            let character = get_character(game, id, character_id, "ConditionalBranch");
            if maniac && com.param(4) == 1 {
                return character.is_some();
            }
            character.is_some_and(|character| game.character(character).facing == com.param(2))
        }
        8 => {
            let frame = game.interpreter(id).frame();
            frame.is_some_and(|frame| frame.data.triggered_by_decision_key)
        }
        // Without sound the music has no type, and those that never repeat are not known: M4
        9 => game.audio.bgm_played_once(game.frames),
        10 => env.is_rpg2k3_commands() && timer(1),
        // Since RPG Maker 2003 1.11
        11 if env.is_rpg2k3e_commands() => match com.param(1) {
            0 => game.has_savegame,
            1 => env.debug_flag,
            2 => match game.system.data.atb_mode {
                SaveSystem::ATB_MODE_ATB_UNSPECIFIED => env.is_english(),
                mode => mode == SaveSystem::ATB_MODE_ATB_WAIT,
            },
            // Fullscreen is the default of the original. M4: the option of the player
            3 => true,
            _ => false,
        },
        13 if maniac => switches.get(variables.get(com.param(1))) == (com.param(2) == 0),
        14 if maniac => {
            let left = variables.get_indirect(com.param(1));
            let right = value_or_variable(game, com.param(2), com.param(3));
            check_operator(left, right, com.param(4))
        }
        // Other and strings, and expressions, which the original has without the patch too
        12 | 15 if maniac => {
            game.command_missing(com.code);
            false
        }
        16 => {
            game.command_missing(com.code);
            false
        }
        11..=15 => false,
        branch => {
            output::warning(format_args!(
                "ConditionalBranch: Branch {branch} unsupported"
            ));
            false
        }
    }
}

fn is_actor_condition_met(game: &Game, actor_id: i32, com: &Command) -> bool {
    let env = &game.env;
    let Some(actor) = game.actors.get(actor_id) else {
        output::warning(format_args!(
            "ConditionalBranch: Invalid actor ID {actor_id}"
        ));
        return false;
    };
    let value = com.param(3);
    match com.param(2) {
        // M6: the EXPlus patch stores the position in the party
        0 => game.party.is_actor_in_party(actor_id),
        1 => actor.name(env) == com.string,
        2 => actor.data.level >= value,
        3 => actor.data.current_hp >= value,
        4 => actor.is_skill_learned(value),
        5 => (0..5).any(|slot| equipment(env, actor, slot) == value),
        6 => actor.has_state(value),
        _ => false,
    }
}

/// `CommandElseBranch`
pub fn command_else_branch(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    game.interpreter_mut(id).command_option_generic(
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
    let interpreter = game.interpreter_mut(id);
    let label = interpreter
        .frame()
        .and_then(|frame| frame.commands.find_label(com.param(0)));
    if let Some(index) = label {
        interpreter.set_index(index);
    }
    true
}

/// `CommandLoop`; the loops with a condition of the Maniac patch are M6.
pub fn command_loop(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if game.env.is_patch_maniac() && com.param_count() >= 5 && com.param(0) != 0 {
        game.command_missing(com.code);
    }
    true
}

/// `CommandBreakLoop`
pub fn command_break_loop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let has_bug = !game.env.is_patch_maniac();
    let interpreter = game.interpreter_mut(id);
    if !has_bug {
        interpreter.skip_to_next_conditional(&[EventCommand::END_LOOP], com.indent.wrapping_sub(1));
        interpreter.set_index(interpreter.index() + 1);
        return true;
    }
    // RPG_RT goes behind the next end of any loop, also of one inside or beside this one.
    // Without one the event ends
    if let Some(frame) = interpreter.frame_mut() {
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
    if game.env.is_patch_maniac() && com.param_count() >= 5 && com.param(0) != 0 {
        game.command_missing(com.code);
    }
    let Some(frame) = game.interpreter_mut(id).frame_mut() else {
        return true;
    };
    let end = frame.data.current_command;
    let before = usize::try_from(end).map_or(0, |end| end + 1);
    let start = (frame.commands.iter().take(before))
        .rposition(|other| other.indent < com.indent || is_loop(other, com.indent));
    if let Some(start) = start {
        if frame.commands[start].indent < com.indent {
            return false;
        }
        frame.data.current_command = start as i32;
    }
    frame.data.current_command += 1;
    true
}

fn is_loop(command: &EventCommand, indent: i32) -> bool {
    command.code == EventCommand::LOOP && command.indent == indent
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
            interpreter.set_index(interpreter.index() + 1);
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
