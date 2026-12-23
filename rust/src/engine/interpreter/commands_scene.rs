//! Commands for other scenes, and the branches after them.

use super::command::Command;
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::message;
use crate::engine::scene::{self, SceneKind, SceneRequest};

/// `CommandEnemyEncounter`
pub fn command_enemy_encounter(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandVictoryHandler`
pub fn command_victory_handler(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandEscapeHandler`
pub fn command_escape_handler(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandDefeatHandler`
pub fn command_defeat_handler(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandEndBattle`
pub fn command_end_battle(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandOpenShop`
pub fn command_open_shop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandTransaction`
pub fn command_transaction(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandNoTransaction`
pub fn command_no_transaction(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandEndShop`
pub fn command_end_shop(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandEnterHeroName`
pub fn command_enter_hero_name(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandPlayMovie`
pub fn command_play_movie(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandOpenSaveMenu`
pub fn command_open_save_menu(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandOpenMainMenu`
pub fn command_open_main_menu(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandOpenLoadMenu`
pub fn command_open_load_menu(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandToggleAtbMode`
pub fn command_toggle_atb_mode(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandGameOver`
pub fn command_game_over(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    scene::set_requested_scene(game, SceneRequest::new(SceneKind::Gameover));
    let interpreter = game.interpreter_mut(id);
    interpreter.set_index(interpreter.index() + 1);
    false
}

/// `CommandReturnToTitleScreen`
pub fn command_return_to_title_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    game.interpreter_mut(id).async_op = Some(AsyncOp::ToTitle);
    true
}

/// `CommandExitGame`
pub fn command_exit_game(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_rpg2k3e_commands() {
        return true;
    }
    if message::is_message_active(game) {
        return false;
    }
    game.interpreter_mut(id).async_op = Some(AsyncOp::ExitGame);
    true
}

/// `CommandToggleFullscreen`
pub fn command_toggle_fullscreen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandOpenVideoOptions`
pub fn command_open_video_options(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `RequestMainMenuScene`, also for the menu key of the player. False if the game does not
/// allow it.
pub fn request_main_menu(game: &mut Game) -> bool {
    todo!("Characters and system: game_interpreter_map.cpp")
}
