//! Conditions such as poison: `src/state.cpp`. The list has the turns for each state of the
//! database, 0 without the state; it can be shorter.

use super::env::Env;
use super::output;
use crate::lcf::{self, State};

/// States from the equipment, which cannot be removed (`PermanentStates`)
pub type PermanentStates = Vec<i32>;

fn has(state_id: i32, states: &[i16]) -> bool {
    lcf::element(states, state_id).is_some_and(|turns| *turns > 0)
}

/// Makes the list longer if it is too short for the state. False if the state is not there
/// afterwards.
pub fn add(
    env: &Env,
    state_id: i32,
    states: &mut Vec<i16>,
    permanent: &PermanentStates,
    allow_battle_states: bool,
) -> bool {
    let Some(state) = lcf::element(&env.db.states, state_id) else {
        output::warning(format_args!(
            "State::Add: Can't add state with invalid ID {state_id}"
        ));
        return false;
    };
    if !allow_battle_states && state.r#type == State::PERSISTENCE_ENDS {
        return false;
    }
    let index = state_id as usize - 1;
    if index >= states.len() {
        states.resize(index + 1, 0);
    }
    states[index] = 1;

    // Ends the states that matter much less than the most important one. The original
    // crashes if all priorities are negative.
    let priority = significant_state(env, states).map_or(0, |state| state.priority);
    let limit = priority.saturating_sub(10);
    for (i, state) in env.db.states.iter().enumerate().take(states.len()) {
        if state.priority <= limit && !permanent.contains(&(i as i32 + 1)) {
            states[i] = 0;
        }
        if states[i] != 0 {
            for (j, immune) in state.easyrpg_immune_states.iter().enumerate() {
                if *immune
                    && !permanent.contains(&(j as i32 + 1))
                    && let Some(turns) = states.get_mut(j)
                {
                    *turns = 0;
                }
            }
        }
    }
    states[index] != 0
}

pub fn remove(env: &Env, state_id: i32, states: &mut [i16], permanent: &PermanentStates) -> bool {
    if lcf::element(&env.db.states, state_id).is_none() {
        output::warning(format_args!(
            "State::Remove: Can't remove state with invalid ID {state_id}"
        ));
        return false;
    }
    match states.get_mut(state_id as usize - 1) {
        Some(turns) if *turns != 0 && !permanent.contains(&state_id) => {
            *turns = 0;
            true
        }
        _ => false,
    }
}

pub fn remove_all(env: &Env, states: &mut [i16], permanent: &PermanentStates) -> bool {
    let mut removed = false;
    for state_id in 1..=states.len() as i32 {
        if has(state_id, states) {
            removed |= remove(env, state_id, states, permanent);
        }
    }
    removed
}

/// `GetSignificantState`: the one that is shown.
pub fn significant_state<'a>(env: &'a Env, states: &[i16]) -> Option<&'a lcf::State> {
    let mut priority = 0;
    let mut significant = None;
    for (state, turns) in env.db.states.iter().zip(states) {
        if *turns <= 0 {
            continue;
        }
        if state.id == State::DEATH_ID {
            return Some(state);
        }
        if state.priority >= priority {
            priority = state.priority;
            significant = Some(state);
        }
    }
    significant
}
