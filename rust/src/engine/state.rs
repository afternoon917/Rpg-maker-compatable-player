//! Conditions such as poison: `src/state.cpp`. The list has the turns for each state of the
//! database, 0 without the state; it can be shorter.

use super::env::Env;
use crate::lcf;

/// States from the equipment, which cannot be removed (`PermanentStates`)
pub type PermanentStates = Vec<i32>;

/// Makes the list longer if it is too short for the state.
#[allow(clippy::ptr_arg)] // goes with the todo!()
pub fn add(
    env: &Env,
    state_id: i32,
    states: &mut Vec<i16>,
    permanent: &PermanentStates,
    allow_battle_states: bool,
) -> bool {
    todo!("State")
}

pub fn remove(env: &Env, state_id: i32, states: &mut [i16], permanent: &PermanentStates) -> bool {
    todo!("State")
}

pub fn remove_all(env: &Env, states: &mut [i16], permanent: &PermanentStates) -> bool {
    todo!("State")
}

/// `GetSignificantState`: the one that is shown.
pub fn significant_state<'a>(env: &'a Env, states: &[i16]) -> Option<&'a lcf::State> {
    todo!("State")
}
