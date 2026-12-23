//! Commands for the screen: transitions, tint, flash, shake, weather, panning and animations.

use super::command::Command;
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::scene::SceneKind;
use crate::engine::system::SystemTransition;
use crate::engine::{message, transition};

/// `CommandPanScreen`
pub fn command_pan_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandShowBattleAnimation`
pub fn command_show_battle_animation(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandEraseScreen`
pub fn command_erase_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    // Skipped before a battle and the end of the game, as in RPG_RT
    let requested = game.scenes.requested_scene();
    if matches!(requested, Some(SceneKind::Battle | SceneKind::Gameover)) {
        return true;
    }
    if game.is_battle_running() {
        return true;
    }
    let kind = match com.param(0) {
        -1 => (game.system).transition(&game.env, SystemTransition::TeleportErase),
        number => transition::erase_type(number),
    };
    game.interpreter_mut(id).async_op = Some(AsyncOp::EraseScreen(kind));
    true
}

/// `CommandShowScreen`
pub fn command_show_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    if game.is_battle_running() {
        return true;
    }
    let kind = match com.param(0) {
        -1 => (game.system).transition(&game.env, SystemTransition::TeleportShow),
        number => transition::show_type(number),
    };
    game.interpreter_mut(id).async_op = Some(AsyncOp::ShowScreen(kind));
    true
}

/// `CommandTintScreen`
pub fn command_tint_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandFlashScreen`
pub fn command_flash_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandShakeScreen`
pub fn command_shake_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandWeatherEffects`
pub fn command_weather_effects(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}
