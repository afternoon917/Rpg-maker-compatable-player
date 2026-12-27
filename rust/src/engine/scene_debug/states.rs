//! The running events as the debug menu shows them: `src/game_interpreter_debug.cpp`.

use crate::engine::common_event;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::interpreter::{EventType, Interpreter};
use crate::lcf::{self, EasyRpgStateRuntimeFlags, EventPage};

/// What the menu needs of a `SaveEventExecState`
#[derive(Clone, Default)]
pub struct ExecState {
    pub wait_movement: bool,
    pub flags: EasyRpgStateRuntimeFlags,
    pub frames: Vec<ExecFrame>,
}

/// The same of a `SaveEventExecFrame`
#[derive(Clone)]
pub struct ExecFrame {
    info: i32,
    event_id: i32,
    maniac_event_id: i32,
    page_id: i32,
    current_command: i32,
    command_count: usize,
}

impl ExecState {
    fn of(interpreter: &Interpreter) -> Self {
        let frames = interpreter.stack.iter().map(|frame| ExecFrame {
            info: frame.data.maniac_event_info,
            event_id: frame.data.event_id,
            maniac_event_id: frame.data.maniac_event_id,
            page_id: frame.data.maniac_event_page_id,
            current_command: frame.data.current_command,
            command_count: frame.commands.len(),
        });
        Self {
            wait_movement: interpreter.state.wait_movement,
            flags: interpreter.state.easyrpg_runtime_flags.clone(),
            frames: frames.collect(),
        }
    }

    /// `GetForegroundInterpreter().GetState()`
    pub fn foreground(game: &Game) -> Self {
        let id = if game.is_battle_running() {
            InterpreterId::Battle
        } else {
            InterpreterId::Foreground
        };
        Self::of(game.interpreter(id))
    }
}

/// `ParallelInterpreterStates`: the parallel events that run, by their IDs
#[derive(Default)]
pub struct ParallelStates {
    pub events: Vec<(i32, ExecState)>,
    pub common_events: Vec<(i32, ExecState)>,
}

impl ParallelStates {
    /// `GetCachedStates`. The common events of a battle of the Maniac patch are left out, as
    /// in the original.
    pub fn of(game: &Game) -> Self {
        let mut states = Self::default();
        if game.map_id() <= 0 {
            return states;
        }
        for event in &game.map.events {
            let is_running = event.data.base.active
                && event.trigger() == Some(EventPage::TRIGGER_PARALLEL)
                && event.has_commands();
            if let Some(interpreter) = &event.interpreter
                && is_running
                && interpreter.is_running()
            {
                let entry = (event.data.id, ExecState::of(interpreter));
                states.events.push(entry);
            }
        }
        for event in &game.map.common_events {
            let data = lcf::element(&game.env.db.commonevents, event.id);
            let is_waiting = data.is_some_and(|data| {
                data.trigger == EventPage::TRIGGER_PARALLEL
                    && common_event::is_switch_on(game, data)
            });
            if let Some(interpreter) = &event.interpreter
                && is_waiting
                && interpreter.is_running()
            {
                let entry = (event.id, ExecState::of(interpreter));
                states.common_events.push(entry);
            }
        }
        states
    }

    pub fn count(&self) -> usize {
        self.events.len() + self.common_events.len()
    }
}

/// `CallStackItem`
pub struct CallStackItem {
    /// `InterpreterExecutionType`
    pub execution: i32,
    pub source: EventType,
    pub event_id: i32,
    pub page_id: i32,
    pub name: String,
    pub current_command: i32,
    pub command_count: usize,
    pub map_has_changed: bool,
}

/// `ManiacEventType`
fn source(info: i32) -> EventType {
    if info & 0x10 != 0 {
        EventType::MapEvent
    } else if info & 0x20 != 0 {
        EventType::CommonEvent
    } else if info & 0x40 != 0 {
        EventType::BattleEvent
    } else {
        EventType::None
    }
}

/// `CreateCallStack`: the newest event first
pub fn call_stack(game: &Game, state: &ExecState) -> Vec<CallStackItem> {
    let items = state.frames.iter().rev().map(|frame| CallStackItem {
        execution: frame.info & 0xF,
        source: source(frame.info),
        event_id: frame.maniac_event_id,
        page_id: frame.page_id,
        name: event_name(game, frame),
        current_command: frame.current_command,
        command_count: frame.command_count,
        map_has_changed: frame.event_id == 0 && frame.maniac_event_id > 0,
    });
    items.collect()
}

/// `GetEventName`
fn event_name(game: &Game, frame: &ExecFrame) -> String {
    match source(frame.info) {
        EventType::MapEvent => {
            if let Some(index) = game.event_index(frame.event_id) {
                return game.event(index).event.name.clone();
            }
            let id = frame.maniac_event_id;
            if id > 0 {
                return format!("[(EV{id:04}) from another map..]");
            }
        }
        EventType::CommonEvent => {
            let events = &game.env.db.commonevents;
            if let Some(event) = lcf::element(events, frame.maniac_event_id) {
                return event.name.clone();
            }
        }
        _ => {}
    }
    String::new()
}

/// `FormatEventName` of a map event
pub fn map_event_title(id: i32, name: &str) -> String {
    if name.is_empty() {
        format!("EV{id:04}")
    } else {
        format!("EV{id:04} '{name}'")
    }
}

/// `FormatEventName` of a common event
pub fn common_event_title(id: i32, name: &str) -> String {
    if name.is_empty() {
        format!("CE{id:04}")
    } else {
        format!("CE{id:04}: '{name}'")
    }
}
