//! Common events: `src/game_commonevent.cpp`.

use super::async_op::AsyncOp;
use super::env::Env;
use super::game::{Game, InterpreterId};
use super::interpreter::{self, EventType, ExecutionType, Interpreter};
use crate::lcf::{self, EventPage, SaveEventExecState};

pub struct CommonEvent {
    pub id: i32,
    /// Only for parallel events with commands. It starts again whenever it ends, but it is
    /// only updated while its switch is on.
    pub interpreter: Option<Box<Interpreter>>,
}

impl CommonEvent {
    pub fn new(env: &Env, id: i32) -> Self {
        let commands = env.common_commands(id);
        let parallel = lcf::element(&env.db.commonevents, id)
            .is_some_and(|event| event.trigger == EventPage::TRIGGER_PARALLEL);
        let interpreter = (parallel && !commands.is_empty()).then(|| {
            let mut interpreter = Box::new(Interpreter::new(false));
            let source = (ExecutionType::Parallel, EventType::CommonEvent);
            interpreter.push_frame(source, commands, id, 0);
            interpreter
        });
        Self { id, interpreter }
    }

    /// `GetSaveData`
    pub fn save_data(&self, env: &Env) -> SaveEventExecState {
        let mut state = match &self.interpreter {
            Some(interpreter) => interpreter.save_state(env),
            None => Default::default(),
        };
        let parallel = lcf::element(&env.db.commonevents, self.id)
            .is_some_and(|event| event.trigger == EventPage::TRIGGER_PARALLEL);
        if parallel && state.stack.is_empty() {
            state.stack.push(Default::default());
        }
        state
    }
}

impl CommonEvent {
    pub fn set_save_data(&mut self, env: &Env, save: SaveEventExecState) {
        if interpreter::has_commands(&save) {
            let interpreter = self.interpreter.get_or_insert_default();
            interpreter.set_state(env, save);
        }
    }
}

pub fn is_switch_on(game: &Game, event: &lcf::CommonEvent) -> bool {
    !event.switch_flag || game.switches.get(event.switch_id)
}

/// One frame of a parallel common event.
pub fn update(game: &mut Game, index: usize, resume_async: bool) -> Option<AsyncOp> {
    let common_event = &game.map.common_events[index];
    common_event.interpreter.as_ref()?;
    let event = lcf::element(&game.env.db.commonevents, common_event.id)?;
    if event.trigger != EventPage::TRIGGER_PARALLEL || !(resume_async || is_switch_on(game, event))
    {
        return None;
    }
    let id = InterpreterId::Common(index);
    interpreter::update(game, id, !resume_async);
    game.interpreter(id).async_op.clone()
}

/// An event that starts by itself in the foreground.
pub fn is_waiting_foreground_execution(game: &Game, index: usize) -> bool {
    let id = game.map.common_events[index].id;
    lcf::element(&game.env.db.commonevents, id).is_some_and(|event| {
        event.trigger == EventPage::TRIGGER_AUTO_START
            && is_switch_on(game, event)
            && !game.env.common_commands(id).is_empty()
    })
}
