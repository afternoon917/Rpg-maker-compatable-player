//! Conditions such as poison: `src/state.cpp`. The list has the turns for each state of the
//! database, 0 without the state; it can be shorter.

use super::env::Env;
use super::output;
use crate::lcf::{self, State};

/// States from the equipment, which cannot be removed (`PermanentStates`)
pub type PermanentStates = Vec<i32>;

pub fn has(state_id: i32, states: &[i16]) -> bool {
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
    let limit = priority.wrapping_sub(10);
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

/// `RemoveAllBattle`: after a battle. A state that persists stays if it never ends by itself or
/// comes from the equipment.
pub fn remove_all_battle(env: &Env, states: &mut [i16], permanent: &PermanentStates) -> bool {
    let mut removed = false;
    for state_id in 1..=states.len() as i32 {
        let Some(state) = lcf::element(&env.db.states, state_id) else {
            output::warning(format_args!(
                "State::RemoveAllBattle: Can't remove state with invalid ID {state_id}"
            ));
            continue;
        };
        if state.r#type == State::PERSISTENCE_PERSISTS
            && (state.auto_release_prob == 0 || permanent.contains(&state_id))
        {
            continue;
        }
        removed |= remove(env, state_id, states, &PermanentStates::new());
    }
    removed
}

/// `GetSignificantRestriction`: doing nothing, then attacking enemies, then attacking allies
pub fn significant_restriction(env: &Env, states: &[i16]) -> i32 {
    let mut significant = State::RESTRICTION_NORMAL;
    for (state, turns) in env.db.states.iter().zip(states) {
        if *turns <= 0 {
            continue;
        }
        match state.restriction {
            State::RESTRICTION_DO_NOTHING => return State::RESTRICTION_DO_NOTHING,
            State::RESTRICTION_ATTACK_ENEMY => significant = State::RESTRICTION_ATTACK_ENEMY,
            State::RESTRICTION_ATTACK_ALLY if significant == State::RESTRICTION_NORMAL => {
                significant = State::RESTRICTION_ATTACK_ALLY;
            }
            _ => {}
        }
    }
    significant
}

/// `GetStateRate`: percent for a rank from A (0) to E (4)
pub fn state_rate(env: &Env, state_id: i32, rank: i32) -> i32 {
    let Some(state) = lcf::element(&env.db.states, state_id) else {
        output::warning(format_args!(
            "State::GetStateRate: Invalid state ID {state_id}"
        ));
        return 0;
    };
    match rank {
        0 => state.a_rate,
        1 => state.b_rate,
        2 => state.c_rate,
        3 => state.d_rate,
        4 => state.e_rate,
        _ => 0,
    }
}

/// `SortedByPriority(GetObjects(states))`: the most important one first
pub fn sorted_by_priority<'a>(env: &'a Env, states: &[i16]) -> Vec<&'a State> {
    let states = env.db.states.iter().zip(states);
    let mut inflicted: Vec<_> = { states }
        .filter(|(_, turns)| **turns > 0)
        .map(|(state, _)| state)
        .collect();
    inflicted.sort_by_key(|state| std::cmp::Reverse((state.priority, state.id)));
    inflicted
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
