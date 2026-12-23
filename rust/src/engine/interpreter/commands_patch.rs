//! Commands of the Maniac patch and of EasyRPG itself. M6 ports them; until then they are
//! reported once and skipped. Without the patch they do nothing, as in the original.

use super::command::Command;
use crate::engine::game::{Game, InterpreterId};

pub fn maniac(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if game.env.is_patch_maniac() {
        game.command_missing(com.code);
    }
    true
}

pub fn easyrpg(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if game.env.has_easyrpg_extensions() {
        game.command_missing(com.code);
    }
    true
}
