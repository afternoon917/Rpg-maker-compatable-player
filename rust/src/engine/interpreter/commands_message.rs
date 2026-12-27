//! Commands for messages, choices, number input and the inn.

use super::command::Command;
use super::shared::{command_string_or_variable_bitfield, value_or_variable_bitfield};
use super::{choices, command_option_generic, resolve_command};
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::message;
use crate::engine::pending_message::{ChoiceContinuation, ChoiceKind, PendingMessage};
use crate::lcf::EventCommand;
use crate::text::replace_placeholders;

/// Lines of a page, and also the most choices
const MAX_LINES: usize = 4;

/// `eOptionInnStay` and `eOptionInnNoStay`
const OPTION_INN_STAY: u8 = 0;
const OPTION_INN_NO_STAY: u8 = 1;

/// `CommandShowInn`
pub fn command_show_inn(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let price = com.param(1);
    if price == 0 {
        if message::is_message_active(game) {
            return false;
        }
        let op = continue_after_inn(game, id, com.indent, price, 0);
        game.interpreter_mut(id).async_op = op;
        return true;
    }
    // A parallel event writes over a message that is there
    let main_flag = game.interpreter(id).main_flag;
    if main_flag && !message::can_show_message(game, true) {
        return false;
    }
    let db = game.env.db.clone();
    let terms = &db.terms;
    let [greeting_1, greeting_2, greeting_3, accept, cancel] = match com.param(0) {
        0 => [
            terms.inn_a_greeting_1.as_str(),
            &terms.inn_a_greeting_2,
            &terms.inn_a_greeting_3,
            &terms.inn_a_accept,
            &terms.inn_a_cancel,
        ],
        1 => [
            terms.inn_b_greeting_1.as_str(),
            &terms.inn_b_greeting_2,
            &terms.inn_b_greeting_3,
            &terms.inn_b_accept,
            &terms.inn_b_cancel,
        ],
        _ => [""; 5],
    };

    let mut pending = PendingMessage {
        from_foreground_interpreter: main_flag,
        choice_reset_color: true,
        show_gold_window: true,
        ..Default::default()
    };
    if game.env.is_rpg2k_e() {
        let price = price.to_string();
        for greeting in [greeting_1, greeting_3] {
            let values = [('V', price.as_str()), ('U', &terms.gold)];
            pending.push_line(game, &replace_placeholders(greeting, &values));
        }
    } else {
        let question = format!("{greeting_1} {price}{} {greeting_2}", terms.gold);
        pending.push_line(game, &question);
        pending.push_line(game, greeting_3);
    }
    pending.push_choice(game, accept, game.party.data.gold >= price);
    pending.push_choice(game, cancel, true);
    expect_answer(
        game,
        id,
        com.indent,
        ChoiceKind::Inn { price },
        &mut pending,
    );
    show(game, id, pending);
    true
}

/// `SetChoiceContinuation` and `ReserveSubcommandIndex`
fn expect_answer(
    game: &mut Game,
    id: InterpreterId,
    indent: i32,
    kind: ChoiceKind,
    pending: &mut PendingMessage,
) {
    pending.choice_continuation = Some(ChoiceContinuation {
        interpreter: game.interpreter_key(id),
        indent,
        kind,
    });
    game.interpreter_mut(id).reserve_subcommand_index(indent);
}

fn show(game: &mut Game, id: InterpreterId, pending: PendingMessage) {
    message::set_pending_message(game, pending);
    game.interpreter_mut(id).state.show_message = true;
}

/// `None` while another message is on the screen.
fn new_event_message(game: &Game, id: InterpreterId) -> Option<PendingMessage> {
    let main_flag = game.interpreter(id).main_flag;
    message::can_show_message(game, main_flag).then(|| PendingMessage {
        is_event_message: true,
        from_foreground_interpreter: main_flag,
        ..Default::default()
    })
}

/// `CommandStay`
pub fn command_stay(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = [EventCommand::NO_STAY, EventCommand::END_INN];
    command_option_generic(game, id, com.indent, OPTION_INN_STAY.into(), &next)
}

/// `CommandNoStay`
pub fn command_no_stay(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = [EventCommand::END_INN];
    command_option_generic(game, id, com.indent, OPTION_INN_NO_STAY.into(), &next)
}

/// `CommandEndInn`
pub fn command_end_inn(_game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    true
}

/// `CommandShowMessage`: with the lines after it, and with a choice or an input of a number
/// if it fits on the same page.
pub fn command_show_message(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let Some(mut pending) = new_event_message(game, id) else {
        return false;
    };
    pending.push_line(game, com.string);
    let Some(commands) = game.interpreter(id).frame().map(|f| f.commands.clone()) else {
        return true;
    };
    let mut index = game.interpreter(id).index() + 1;
    let command_at = |index: i32| commands.get(usize::try_from(index).ok()?);
    while let Some(next) = command_at(index) {
        let next = match resolve_command(game, id, next) {
            true => &game.interpreter(id).resolved_command,
            false => next,
        };
        if next.code != EventCommand::SHOW_MESSAGE_2 {
            break;
        }
        pending.push_line(game, &next.string);
        index += 1;
    }
    // The choices are looked for from here
    game.interpreter_mut(id).set_index(index);
    let lines = pending.texts.len();
    if let Some(next) = command_at(index) {
        let resolved =
            resolve_command(game, id, next).then(|| game.interpreter(id).resolved_command.clone());
        let next = match &resolved {
            Some(resolved) => Command::resolved(resolved, 0),
            None => Command::new(next, 2),
        };
        if next.code == EventCommand::SHOW_CHOICE {
            let choices = choices(game, id, MAX_LINES as i32);
            if lines + choices.len() <= MAX_LINES {
                setup_choices(game, id, &next, &choices, &mut pending);
                index += 1;
            }
        } else if next.code == EventCommand::INPUT_NUMBER && lines < MAX_LINES {
            pending.push_num_input(next.param(1), next.param(0));
            index += 1;
        }
    }
    game.interpreter_mut(id).set_index(index);
    show(game, id, pending);
    true
}

/// `SetupChoices`
fn setup_choices(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
    choices: &[String],
    pending: &mut PendingMessage,
) {
    let now = com.reread(game, id);
    pending.choice_cancel_type = now.param(0);
    let indent = now.indent;
    for choice in choices.iter().take(MAX_LINES) {
        pending.push_choice(game, choice, true);
    }
    expect_answer(game, id, indent, ChoiceKind::Choice, pending);
}

/// `CommandMessageOptions`
pub fn command_message_options(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !message::can_show_message(game, game.interpreter(id).main_flag) {
        return false;
    }
    let data = &mut game.system.data;
    data.message_transparent = i32::from(com.param(0) != 0);
    data.message_position = com.param(1);
    data.message_prevent_overlap = i32::from(com.param(2) != 0);
    data.message_continue_events = i32::from(com.param(3) != 0);
    true
}

/// `CommandChangeFaceGraphic`
pub fn command_change_face_graphic(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !message::can_show_message(game, game.interpreter(id).main_flag) {
        return false;
    }
    let name = command_string_or_variable_bitfield(game, com, 3, 0, 4).to_owned();
    let index = value_or_variable_bitfield(game, com, 3, 1, 0);
    let data = &mut game.system.data;
    data.face_name = name;
    data.face_id = index;
    data.face_right = com.param(1) != 0;
    data.face_flip = com.param(2) != 0;
    true
}

/// `CommandShowChoices`
pub fn command_show_choices(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let Some(mut pending) = new_event_message(game, id) else {
        return false;
    };
    let choices = choices(game, id, MAX_LINES as i32);
    setup_choices(game, id, com, &choices, &mut pending);
    show(game, id, pending);
    // The event goes on with the options in the next frame, also without a window
    game.interpreter_mut(id).go_behind_command();
    false
}

/// `CommandShowChoiceOption`
pub fn command_show_choice_option(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let next = [
        EventCommand::SHOW_CHOICE_OPTION,
        EventCommand::SHOW_CHOICE_END,
    ];
    command_option_generic(game, id, com.indent, com.param(0), &next)
}

/// `CommandShowChoiceEnd`
pub fn command_show_choice_end(_game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    true
}

/// `CommandInputNumber`
pub fn command_input_number(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let Some(mut pending) = new_event_message(game, id) else {
        return false;
    };
    pending.push_num_input(com.param(1), com.param(0));
    show(game, id, pending);
    true
}

/// `ContinuationShowInnStart`: answer 0 is to stay.
fn continue_after_inn(
    game: &mut Game,
    id: InterpreterId,
    indent: i32,
    price: i32,
    answer: i32,
) -> Option<AsyncOp> {
    let stays = answer == 0;
    let option = if stays {
        OPTION_INN_STAY
    } else {
        OPTION_INN_NO_STAY
    };
    let interpreter = game.interpreter_mut(id);
    interpreter.set_subcommand_index(indent, option);
    if !stays {
        return None;
    }
    if price != 0 {
        game.party.gain_gold(&game.env, price.wrapping_neg());
    }
    Some(AsyncOp::CallInn)
}

/// Runs what a choice was for, when the player has answered: `choice_result` from 0, or the
/// type of the cancel branch. The interpreter can be gone, then nothing happens.
pub fn continue_after_choice(
    game: &mut Game,
    continuation: ChoiceContinuation,
    choice_result: i32,
) -> Option<AsyncOp> {
    let id = game.find_interpreter(continuation.interpreter)?;
    let indent = continuation.indent;
    match continuation.kind {
        ChoiceKind::Inn { price } => continue_after_inn(game, id, indent, price, choice_result),
        ChoiceKind::Choice => {
            let interpreter = game.interpreter_mut(id);
            interpreter.set_subcommand_index(indent, choice_result as u8);
            None
        }
    }
}
