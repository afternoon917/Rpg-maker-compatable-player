//! Values that `Control variables` can read: `src/game_interpreter_control_variables.cpp`.
//! The functions for the Maniac patch come with M6.

use crate::engine::game::{Game, InterpreterId};

/// Between two numbers in any order.
pub fn random(game: &mut Game, first: i32, second: i32) -> i32 {
    game.rand.number(first.min(second), first.max(second))
}

pub fn item(game: &Game, op: i32, item_id: i32) -> i32 {
    todo!("Interpreter and pictures")
}

pub fn actor(game: &Game, op: i32, actor_id: i32) -> i32 {
    todo!("Interpreter and pictures")
}

pub fn event(game: &Game, id: InterpreterId, op: i32, event_id: i32) -> i32 {
    todo!("Interpreter and pictures")
}

pub fn other(game: &Game, op: i32) -> i32 {
    todo!("Interpreter and pictures")
}

/// M5. Without a battle the original gives 0.
pub fn enemy(_game: &Game, _op: i32, _enemy_index: i32) -> i32 {
    0
}
