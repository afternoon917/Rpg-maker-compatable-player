//! Running event commands: `src/game_interpreter.cpp` without the commands.
//!
//! An interpreter lives inside of what owns it: the map, a map event, a common event or a battle.
//! It stays there while it runs, and every function gets the game and an [`InterpreterId`].
//! That way a command can change everything, also the event that runs it.

pub mod battle;
mod command;
mod commands_battle;
mod commands_character;
mod commands_easyrpg;
mod commands_flow;
mod commands_maniac;
pub mod commands_maniac_battle;
mod commands_maniac_picture;
mod commands_map;
pub(super) mod commands_message;
mod commands_party;
mod commands_picture;
pub(super) mod commands_scene;
mod commands_screen;
mod commands_strings;
mod commands_system;
mod commands_values;
pub(super) mod control_variables;
mod dispatch;
mod key_input;
pub(super) mod shared;

#[cfg(test)]
pub use commands_strings::try_command;
pub use key_input::KeyInputState;

use command::Command;

use super::async_op::AsyncOp;
use super::battler::BattlerId;
use super::command_list::CommandList;
use super::env::Env;
use super::game::{CharId, Game, InterpreterId};
use super::input::Button;
use super::scene::{self, SceneRequest};
use super::variables::Op;
use super::{
    character, dynrpg, event, map, message, output, party, player, runtime_patches,
    scene_battle_2k3, system,
};
use crate::lcf::{EventCommand, SaveEventExecFrame, SaveEventExecState};

/// Commands in one frame
const LOOP_LIMIT: i32 = 10000;
const CALL_STACK_LIMIT: usize = 1000;
/// "No option was chosen" in `subcommand_path`
pub const SUBCOMMAND_SENTINEL: u8 = 255;

/// `InterpreterExecutionType`, with the numbers of the Maniac patch
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionType {
    Action = 0,
    Touch = 1,
    Collision = 2,
    AutoStart = 3,
    Parallel = 4,
    Call = 5,
    BattleStart = 6,
    BattleParallel = 7,
    /// The numbers from here on are not saved
    DeathHandler = 10,
    Eval = 11,
    DebugCall = 12,
    ManiacHook = 13,
}

/// `InterpreterEventType`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventType {
    None = 0,
    MapEvent = 1,
    CommonEvent = 2,
    BattleEvent = 3,
}

/// Who to give an answer that comes frames later. See `Game::find_interpreter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpreterKey {
    Foreground,
    /// ID of a map event
    Event(i32),
    /// ID of a common event
    Common(i32),
    Battle,
    BattleHook,
}

/// An event that waits for the result of a scene: the place of its command. The original gives
/// the scene a function. It is no `Continuation`, because the scene itself answers when it is
/// left, before anything else goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BranchTarget {
    interpreter: InterpreterKey,
    indent: i32,
}

impl BranchTarget {
    /// For the command that runs now. Also makes the place for the result, so that the saved
    /// state has it from now on.
    pub fn reserve(game: &mut Game, id: InterpreterId, indent: i32) -> Self {
        game.interpreter_mut(id).reserve_subcommand_index(indent);
        Self {
            interpreter: game.interpreter_key(id),
            indent,
        }
    }

    /// The event goes on with this branch. Nothing happens if there is no such event any more.
    pub fn choose(self, game: &mut Game, branch: u8) {
        if let Some(id) = game.find_interpreter(self.interpreter) {
            let interpreter = game.interpreter_mut(id);
            interpreter.set_subcommand_index(self.indent, branch);
        }
    }
}

/// An entry of the call stack.
#[derive(Clone)]
pub struct Frame {
    /// `commands` is empty here.
    pub data: SaveEventExecFrame,
    pub commands: CommandList,
}

/// A command that a plugin of the DynRPG patch has changed in the list of its frame
/// (`DynRpgRestore`)
#[derive(Clone)]
struct ChangedCommand {
    /// Index in `stack`
    frame: usize,
    index: i32,
    original: EventCommand,
}

#[derive(Clone, Default)]
pub struct Interpreter {
    /// This is the one for events that stop the player.
    pub main_flag: bool,
    /// Commands in this frame
    pub loop_count: i32,
    /// `stack` and `keyinput_...` are empty here, see the next two fields.
    pub state: SaveEventExecState,
    pub stack: Vec<Frame>,
    pub keyinput: KeyInputState,
    /// What the last command wants from the scene. It stays until the next `update`.
    pub async_op: Option<AsyncOp>,
    /// What the last `Call command` stood for (`resolved_cmd`)
    pub resolved_command: EventCommand,
    /// `_dynrpg_restore`
    changed_command: Option<Box<ChangedCommand>>,
}

impl Interpreter {
    pub fn new(main_flag: bool) -> Self {
        Self {
            main_flag,
            ..Default::default()
        }
    }

    /// Ends all events. `loop_count` stays.
    pub fn clear(&mut self) {
        self.state = Default::default();
        self.stack.clear();
        self.keyinput = Default::default();
        self.async_op = None;
        self.changed_command = None;
    }

    pub fn is_running(&self) -> bool {
        !self.stack.is_empty()
    }

    /// False if this was the last turn of the loop that is allowed in this frame.
    fn count_loop(&mut self) -> bool {
        self.loop_count += 1;
        self.loop_count < LOOP_LIMIT
    }

    pub fn reached_loop_limit(&self) -> bool {
        self.loop_count >= LOOP_LIMIT
    }

    /// `GetFrame`. A command always has one, also after it ended the last event: then the
    /// index of a frame that is gone does not matter.
    pub fn frame(&self) -> Option<&Frame> {
        self.stack.last()
    }

    pub fn frame_mut(&mut self) -> Option<&mut Frame> {
        self.stack.last_mut()
    }

    /// The index of the command that runs (`GetFrame().current_command`).
    pub fn index(&self) -> i32 {
        self.frame().map_or(0, |frame| frame.data.current_command)
    }

    pub fn set_index(&mut self, index: i32) {
        if let Some(frame) = self.frame_mut() {
            frame.data.current_command = index;
        }
    }

    /// For a command that is done but stops for this frame: the next one comes after it.
    pub fn go_behind_command(&mut self) {
        self.set_index(self.index() + 1);
    }

    /// The part of `PushInternal` for a frame that is allowed.
    pub fn push_frame(
        &mut self,
        (execution, source): (ExecutionType, EventType),
        commands: CommandList,
        event_id: i32,
        event_page_id: i32,
    ) {
        let mut info = (source as i32) << 4;
        if execution as i32 <= ExecutionType::BattleParallel as i32 {
            info |= execution as i32;
        }
        let from_map = source == EventType::MapEvent;
        let frame = self.stack.len();
        self.changed_command
            .take_if(|changed| changed.frame >= frame);
        self.stack.push(Frame {
            data: SaveEventExecFrame {
                id: self.stack.len() as i32 + 1,
                triggered_by_decision_key: execution == ExecutionType::Action,
                event_id: if from_map { event_id } else { 0 },
                maniac_event_id: event_id,
                maniac_event_page_id: event_page_id,
                maniac_event_info: info,
                ..Default::default()
            },
            commands,
        });
    }

    /// Replaces the command that runs now in the list of its frame. The original comes back when
    /// another command runs ([`Interpreter::restore_other_command`]), so a command that is
    /// repeated until it is done stays as it is now.
    pub fn change_command(&mut self, command: EventCommand) {
        let depth = self.stack.len();
        let Some(frame) = self.stack.last_mut() else {
            return;
        };
        let index = frame.data.current_command;
        let place = usize::try_from(index).ok();
        let Some(place) = place.and_then(|index| frame.commands.edit().get_mut(index)) else {
            return;
        };
        let original = std::mem::replace(place, command);
        self.changed_command.get_or_insert_with(|| {
            Box::new(ChangedCommand {
                frame: depth - 1,
                index,
                original,
            })
        });
    }

    /// `RestoreDynRpgCommand`, before each command
    pub fn restore_other_command(&mut self) {
        let Some(changed) = &self.changed_command else {
            return;
        };
        if (changed.frame + 1, changed.index) == (self.stack.len(), self.index()) {
            return;
        }
        let Some(changed) = self.changed_command.take() else {
            return;
        };
        // Its event can be over
        if let Some(frame) = self.stack.get_mut(changed.frame)
            && let Some(command) = frame.commands.edit().get_mut(changed.index as usize)
        {
            *command = changed.original;
        }
    }

    /// The chosen option of the branch at this depth.
    pub fn subcommand_index(&self, indent: i32) -> u8 {
        let path = self.frame().map(|frame| &frame.data.subcommand_path);
        path.and_then(|path| path.get(usize::try_from(indent).ok()?))
            .copied()
            .unwrap_or(SUBCOMMAND_SENTINEL)
    }

    pub fn set_subcommand_index(&mut self, indent: i32, option: u8) {
        if let Some(place) = self.subcommand_place(indent) {
            *place = option;
        }
    }

    /// `ReserveSubcommandIndex` alone, before the player has answered: the saved state then
    /// has a place for this depth already.
    pub fn reserve_subcommand_index(&mut self, indent: i32) {
        self.subcommand_place(indent);
    }

    fn subcommand_place(&mut self, indent: i32) -> Option<&mut u8> {
        // A real event has less than 100 levels; the original asks for any size
        let indent = usize::try_from(indent).ok().filter(|n| *n < 0x100000)?;
        let path = &mut self.stack.last_mut()?.data.subcommand_path;
        if indent >= path.len() {
            path.resize(indent + 1, SUBCOMMAND_SENTINEL);
        }
        path.get_mut(indent)
    }

    /// `SetupWait`: tenths of a second.
    pub fn setup_wait(&mut self, duration: i32) {
        self.state.wait_time = match duration {
            0 => 1,
            // `duration * 60 / 10` as the original is compiled: it multiplies by 6, which
            // only differs for waits that no editor writes
            _ => duration.wrapping_mul(6),
        };
    }

    pub fn setup_wait_frames(&mut self, duration: i32) {
        self.state.wait_time = if duration == 0 { 1 } else { duration };
    }

    /// `EndEventProcessing`: the event ends before the next command.
    pub fn end_event_processing(&mut self) {
        if let Some(frame) = self.stack.last_mut() {
            frame.data.current_command = frame.commands.len() as i32;
        }
    }

    /// `GetSaveState`: the state in the form of a saved game.
    pub fn save_state(&self, env: &Env) -> SaveEventExecState {
        let mut state = self.state.clone();
        state.stack = (self.stack.iter())
            .map(|frame| {
                let mut data = frame.data.clone();
                data.commands = frame.commands.to_vec();
                data
            })
            .collect();
        self.keyinput.to_save(&mut state, env);
        state
    }

    /// `SetState`: goes on with a saved state.
    pub fn set_state(&mut self, env: &Env, mut save: SaveEventExecState) {
        self.clear();
        self.keyinput = KeyInputState::from_save(&save, env);
        self.stack = (std::mem::take(&mut save.stack).into_iter())
            .map(|mut data| Frame {
                commands: CommandList::new(std::mem::take(&mut data.commands)),
                data,
            })
            .collect();
        self.state = save;
    }
}

/// Whether a parallel event was in the middle of something when it was saved. RPG_RT saves a
/// stack without commands if not.
pub fn has_commands(save: &SaveEventExecState) -> bool {
    (save.stack.first()).is_some_and(|frame| !frame.commands.is_empty())
}

/// `ResolveEventCommand`: a `Call command` of the Maniac patch stands for another command. True
/// if this is one, then the other one is in `resolved_command` until the next question. It is
/// made anew each time, which can write variables and draw random numbers.
#[inline]
pub fn resolve_command(game: &mut Game, id: InterpreterId, command: &EventCommand) -> bool {
    command.code == EventCommand::MANIAC_CALL_COMMAND
        && game.env.is_patch_maniac()
        && commands_maniac::resolve(game, id, &Command::new(command, 0))
}

/// Code and indent of a command, or of the one that it stands for
#[inline]
fn resolved_place(game: &mut Game, id: InterpreterId, command: &EventCommand) -> (i32, i32) {
    if resolve_command(game, id, command) {
        let resolved = &game.interpreter(id).resolved_command;
        return (resolved.code, resolved.indent);
    }
    (command.code, command.indent)
}

/// `SkipToNextConditional`: goes to the next command with one of these codes that is not deeper
/// than `indent`.
fn skip_to_next_conditional(game: &mut Game, id: InterpreterId, codes: &[i32], indent: i32) {
    let Some(frame) = game.interpreter(id).frame() else {
        return;
    };
    let commands = frame.commands.clone();
    let Some(index) = usize::try_from(frame.data.current_command)
        .ok()
        .filter(|index| *index < commands.len())
    else {
        return;
    };
    let found = commands[index + 1..].iter().position(|command| {
        let (code, own_indent) = resolved_place(game, id, command);
        own_indent <= indent && codes.contains(&code)
    });
    let index = found.map_or(commands.len(), |found| index + 1 + found);
    game.interpreter_mut(id).set_index(index as i32);
}

/// `CommandOptionGeneric`: the start of a branch, such as `Else` or an option of a choice.
/// It runs if it was chosen, else it is skipped up to one of the `next` commands.
/// `option` is the whole number of the command: one that no byte holds matches nothing.
fn command_option_generic(
    game: &mut Game,
    id: InterpreterId,
    indent: i32,
    option: i32,
    next: &[i32],
) -> bool {
    let interpreter = game.interpreter_mut(id);
    if i32::from(interpreter.subcommand_index(indent)) == option {
        interpreter.set_subcommand_index(indent, SUBCOMMAND_SENTINEL);
    } else {
        skip_to_next_conditional(game, id, next, indent);
    }
    true
}

/// `GetChoices`: the texts of the options after this command.
fn choices(game: &mut Game, id: InterpreterId, max_choices: i32) -> Vec<String> {
    let mut choices = Vec::new();
    let Some(commands) = game.interpreter(id).frame().map(|f| f.commands.clone()) else {
        return choices;
    };
    let start = usize::try_from(game.interpreter(id).index()).unwrap_or(0) + 1;
    let Some(first) = commands.get(start) else {
        return choices;
    };
    let (_, first_indent) = resolved_place(game, id, first);
    for command in &commands[start..] {
        let command = match resolve_command(game, id, command) {
            true => &game.interpreter(id).resolved_command,
            false => command,
        };
        if command.indent != first_indent {
            continue;
        }
        match command.code {
            EventCommand::SHOW_CHOICE_END => break,
            EventCommand::SHOW_CHOICE_OPTION
                if command.parameters.first().is_some_and(|n| *n < max_choices) =>
            {
                choices.push(command.string.clone());
            }
            _ => {}
        }
    }
    choices
}

/// `PushInternal`: starts an event on top of the running ones. Empty lists do nothing.
pub fn push(
    game: &mut Game,
    id: InterpreterId,
    source: (ExecutionType, EventType),
    commands: CommandList,
    event_id: i32,
    event_page_id: i32,
) {
    if commands.is_empty() {
        return;
    }
    let interpreter = game.interpreter(id);
    if interpreter.stack.len() > CALL_STACK_LIMIT {
        game.error(format_args!(
            "Call Event limit ({CALL_STACK_LIMIT}) has been exceeded"
        ));
        return;
    }
    if interpreter.stack.is_empty() && interpreter.main_flag && !game.is_battle_running() {
        system::clear_message_face(game);
        game.player.data.menu_calling = false;
        game.player.data.encounter_calling = false;
    }
    let interpreter = game.interpreter_mut(id);
    interpreter.push_frame(source, commands, event_id, event_page_id);
}

/// Starts the active page of a map event.
pub fn push_event(game: &mut Game, id: InterpreterId, index: usize, execution: ExecutionType) {
    let event = game.event(index);
    let page_id = event.active_page().map_or(0, |page| page.data.id);
    let (commands, event_id) = (event.commands(), event.data.id);
    let source = (execution, EventType::MapEvent);
    push(game, id, source, commands, event_id, page_id);
}

/// `index` counts in `map.common_events`.
pub fn push_common_event(
    game: &mut Game,
    id: InterpreterId,
    index: usize,
    execution: ExecutionType,
) {
    let event_id = game.map.common_events[index].id;
    let commands = game.env.common_commands(event_id);
    let source = (execution, EventType::CommonEvent);
    push(game, id, source, commands, event_id, 0);
}

/// Runs commands until one has to wait or the event ends (`Game_Interpreter::Update`).
/// Afterwards the owner asks for `async_op`.
pub fn update(game: &mut Game, id: InterpreterId, reset_loop_count: bool) {
    let interpreter = game.interpreter_mut(id);
    if reset_loop_count {
        interpreter.loop_count = 0;
    }
    interpreter.async_op = None;
    if !interpreter.is_running() {
        return;
    }

    if game.env.debug_flag
        && game.input.is_triggered(Button::DebugAbortEvent)
        && !game.is_battle_running()
    {
        if message::is_message_active(game) {
            message::finish_message_processing(game);
        }
        if !(game.player.data.base.move_route.move_commands).is_empty() {
            character::cancel_move_route(game, CharId::Player);
        }
        game.interpreter_mut(id).end_event_processing();
        return;
    }

    game.env.active_flags_of = Some(id);
    copy_active_flags(game, id);
    if game.interpreter(id).loop_count < LOOP_LIMIT {
        while step(game, id) {}
    }

    let interpreter = game.interpreter(id);
    if interpreter.loop_count >= LOOP_LIMIT {
        let event_id = interpreter.frame().map_or(0, |frame| frame.data.event_id);
        output::debug(format_args!("Event {event_id} exceeded execution limit"));
    }
    // The conditions of the pages are asked with the flags of this interpreter, too
    if map::need_refresh(game) {
        map::refresh(game);
    }
    game.env.active_flags = Default::default();
    game.env.active_flags_of = None;
}

/// The original points to the flags of the interpreter that runs. This has to be called
/// whenever they can have changed during `update`.
pub fn copy_active_flags(game: &mut Game, id: InterpreterId) {
    if game.env.active_flags_of == Some(id) {
        game.env.active_flags = game.interpreter(id).state.easyrpg_runtime_flags.clone();
    }
}

/// One turn of the loop of `Update`. False ends it for this frame.
///
/// Looking for the interpreter costs about as much as a short command, so this does it only
/// again where something else can have changed it.
fn step(game: &mut Game, id: InterpreterId) -> bool {
    if game.report.error.is_some() {
        return false;
    }
    let has_requested_scene = game.scenes.has_requested_scene();
    let mut interpreter = game.interpreter_mut(id);
    // Only one command is allowed after a scene was called
    if has_requested_scene && interpreter.loop_count > 0 {
        return false;
    }

    if let Some(op) = &interpreter.async_op {
        if *op == AsyncOp::YieldRepeat {
            interpreter.set_index(interpreter.index() - 1);
        }
        return false;
    }

    if interpreter.main_flag {
        if player::is_boarding_or_unboarding(game)
            || player::is_vehicle_ascending_or_descending(game)
            || message::is_message_pending(game)
        {
            return false;
        }
        interpreter = game.interpreter_mut(id);
    } else if interpreter.state.show_message {
        if message::is_message_active(game) {
            return false;
        }
        interpreter = game.interpreter_mut(id);
    }

    let state = &mut interpreter.state;
    state.show_message = false;
    state.abort_on_escape = false;
    if state.wait_time > 0 {
        state.wait_time -= 1;
        return false;
    }
    let (wait_key_enter, wait_movement) = (state.wait_key_enter, state.wait_movement);
    let wait_key_input = interpreter.keyinput.wait;
    if wait_key_enter {
        if message::is_message_active(game) || !game.input.is_triggered(Button::Decision) {
            return false;
        }
        game.interpreter_mut(id).state.wait_key_enter = false;
    }
    if wait_movement {
        if map::is_any_move_pending(game) {
            return false;
        }
        game.interpreter_mut(id).state.wait_movement = false;
    }
    if wait_key_input && !key_input::update(game, id) {
        return false;
    }

    if map::need_refresh(game) && game.interpreter(id).is_running() {
        // This can end the event that runs
        map::refresh(game);
        copy_active_flags(game, id);
    }
    let interpreter = game.interpreter(id);
    let Some(frame) = interpreter.frame() else {
        return false;
    };
    let index = frame.data.current_command;
    let Some(command) = usize::try_from(index)
        .ok()
        .filter(|index| *index < frame.commands.len())
    else {
        return on_finish_stack_frame(game, id) && game.interpreter_mut(id).count_loop();
    };

    // The frame where the index goes on is this one, also when the command pushes another
    let (mut depth, mut commands) = (interpreter.stack.len() - 1, frame.commands.clone());
    if !game.dynrpg.plugins.is_empty() {
        dynrpg::on_event_command(game, id);
        let interpreter = game.interpreter(id);
        depth = interpreter.stack.len() - 1;
        commands = interpreter.stack[depth].commands.clone();
    }
    let goes_on = execute_command(game, id, &commands[command]);
    if game.is_battle_running() {
        runtime_patches::update_scaling(game);
        // A battle of 2003 that is won ends the event behind this command. The question takes a
        // random number while there is an enemy.
        if goes_on && game.env.is_rpg2k3() && super::battle::check_win(game) {
            return false;
        }
    }
    if !goes_on {
        return false;
    }
    let interpreter = game.interpreter_mut(id);
    if let Some(frame) = interpreter.stack.get_mut(depth)
        && frame.data.current_command == index
    {
        frame.data.current_command += 1;
    }
    interpreter.count_loop()
}

/// `ExecuteCommand`
fn execute_command(game: &mut Game, id: InterpreterId, command: &EventCommand) -> bool {
    if let Some(coverage) = &mut game.report.coverage {
        *coverage.entry(command.code).or_default() += 1;
    }
    match dispatch::handler(command.code, id, game.env.is_rpg2k()) {
        Some((handler, min_parameters)) => {
            handler(game, id, &Command::new(command, min_parameters))
        }
        None => true,
    }
}

/// `OnFinishStackFrame`: false if this was the first event of the stack.
fn on_finish_stack_frame(game: &mut Game, id: InterpreterId) -> bool {
    let interpreter = game.interpreter(id);
    let main_flag = interpreter.main_flag;
    let is_base_frame = interpreter.stack.len() == 1;
    let event_id = interpreter.frame().map_or(0, |frame| frame.data.event_id);

    if is_base_frame && main_flag && !game.is_battle_running() {
        system::clear_message_face(game);
    }
    if is_base_frame && event_id > 0 {
        match game.event_index(event_id) {
            None => game.error(format_args!(
                "Call stack finished with invalid event id {event_id}. \
                 This can be caused by a vehicle teleport?"
            )),
            Some(index) if main_flag => event::on_finish_foreground_event(game, index),
            Some(_) => {}
        }
    }

    let interpreter = game.interpreter_mut(id);
    if is_base_frame && !main_flag {
        // A parallel event starts again in the next frame
        interpreter.set_index(0);
    } else {
        interpreter.stack.pop();
    }
    if is_base_frame {
        let flags = &mut interpreter.state.easyrpg_runtime_flags;
        flags.conf_override_active = false;
        copy_active_flags(game, id);
    }
    !is_base_frame
}

/// `GetCurrentEventId`: 0 in a common event.
pub fn current_event_id(game: &Game, id: InterpreterId) -> i32 {
    let frame = game.interpreter(id).frame();
    frame.map_or(0, |frame| frame.data.event_id)
}

/// `GetOriginalEventId`: the event at the start of the call stack.
pub fn original_event_id(game: &Game, id: InterpreterId) -> i32 {
    let frame = game.interpreter(id).stack.first();
    frame.map_or(0, |frame| frame.data.event_id)
}

/// `GetThisEventId`: what "this event" means for a command. RPG Maker 2003 English also
/// knows it in a common event that a map event has called.
pub fn this_event_id(game: &Game, id: InterpreterId) -> i32 {
    let event_id = current_event_id(game, id);
    if event_id == 0 && (game.env.is_rpg2k3_e() || game.env.is_patch_common_this_event()) {
        let stack = &game.interpreter(id).stack;
        return (stack.iter().rev())
            .map(|frame| frame.data.event_id)
            .find(|event_id| *event_id != 0)
            .unwrap_or(0);
    }
    event_id
}

/// `GetCharacter`: the character that a command names. Writes a warning if there is none.
pub fn get_character(
    game: &Game,
    id: InterpreterId,
    character_id: i32,
    origin: &str,
) -> Option<CharId> {
    get_character_or(game, id, character_id, origin, |character_id| {
        output::warning(format_args!(
            "{origin}: Unknown event with id {character_id}"
        ));
    })
}

/// `GetCharacter` with `silent`: only "this event" where there is none writes a warning.
pub fn has_character(game: &Game, id: InterpreterId, character_id: i32, origin: &str) -> bool {
    get_character_or(game, id, character_id, origin, |_| {}).is_some()
}

fn get_character_or(
    game: &Game,
    id: InterpreterId,
    character_id: i32,
    origin: &str,
    warn: impl FnOnce(i32),
) -> Option<CharId> {
    let mut character_id = character_id;
    if character_id == character::CHAR_THIS_EVENT {
        character_id = this_event_id(game, id);
        if character_id == 0 {
            output::warning(format_args!(
                "{origin}: Can't use ThisEvent in common event: Not called from a map event"
            ));
            return None;
        }
    }
    // An event with the ID of the party or a vehicle finds these instead of itself
    let character = character::get(game, character_id, character_id);
    if character.is_none() {
        warn(character_id);
    }
    character
}

/// `Game_Interpreter_Map::OnMapChange` of the foreground interpreter.
pub fn on_map_change(game: &mut Game) {
    for frame in &mut game.map.foreground.stack {
        frame.data.event_id = 0;
    }
    if message::is_message_active(game) && message::is_from_parallel_interpreter(game) {
        message::finish_message_processing(game);
    }
}

/// `Scene::instance->OnEventHpChanged`: only the battle of 2003 shows a number.
pub fn on_event_hp_changed(game: &mut Game, battler: BattlerId, change: i32) {
    if game.scenes.current() == scene::SceneKind::Battle && !game.battle.is_scene_of_2000 {
        scene_battle_2k3::on_event_hp_changed(game, battler, change);
    }
}

/// `CheckGameOver`: true if the last actor died and the scene was called. Draws a random
/// number if someone can still act.
pub fn check_game_over(game: &mut Game) -> bool {
    if game.is_battle_running() || party::is_any_active(game) {
        return false;
    }
    // An empty party is allowed
    if game.party.actor_ids().next().is_none() {
        return false;
    }
    scene::set_requested_scene(game, SceneRequest::Gameover);
    true
}

/// `Game_Variables::Set` with the hook of the patches, for who refreshes the map itself
pub fn set_variable_without_refresh(game: &mut Game, variable_id: i32, value: i32) {
    game.variables.op(variable_id, Op::Set, value);
    on_variable_changed(game, variable_id);
}

/// What most commands do that give a variable a value.
pub fn set_variable(game: &mut Game, variable_id: i32, value: i32) {
    game.variables.op(variable_id, Op::Set, value);
    game.map.set_need_refresh_for_var_change(variable_id);
    on_variable_changed(game, variable_id);
}

pub use super::runtime_patches::on_variable_range_changed;

/// Hook of patches that watch variables (`RuntimePatches::OnVariableChanged`).
#[inline]
pub fn on_variable_changed(game: &mut Game, variable_id: i32) {
    on_variable_range_changed(game, variable_id, variable_id);
}
