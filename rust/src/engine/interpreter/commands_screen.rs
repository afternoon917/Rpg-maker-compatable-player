//! Commands for the screen: transitions, tint, flash, shake, weather, panning and animations.

use super::command::Command;
use super::shared::value_or_variable_bitfield;
use super::{get_character, this_event_id};
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::player::{self, PixelPan};
use crate::engine::scene::SceneKind;
use crate::engine::system::SystemTransition;
use crate::engine::{character, message, screen, transition};
use crate::lcf::SavePartyLocation;

/// `CommandPanScreen`
pub fn command_pan_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let speed = com.param(3).clamp(1, 6);
    let Game { env, player, .. } = game;
    let mut waits = matches!(com.param(0), 2 | 3) && com.param(4) != 0;
    match com.param(0) {
        0 => player.data.pan_state = SavePartyLocation::PAN_STATE_FIXED,
        1 => player.data.pan_state = SavePartyLocation::PAN_STATE_FOLLOW,
        2 => player.start_pan(env, com.param(1), com.param(2), speed),
        3 => player.reset_pan(env, speed),
        _ => {}
    }
    if env.is_patch_maniac() && com.param_count() > 5 {
        // Moves the map by pixels
        let flags = com.param(4);
        waits = flags & 1 != 0;
        let operation = com.param(0);
        if (4..=7).contains(&operation) {
            let x = value_or_variable_bitfield(game, com, 1, 0, 2);
            let y = value_or_variable_bitfield(game, com, 1, 1, 3);
            let speed = value_or_variable_bitfield(game, com, 1, 2, 5);
            let is_absolute = operation >= 6;
            let pan = PixelPan {
                interpolated: matches!(operation, 5 | 7),
                centered: is_absolute && flags & 2 != 0,
                relative: !is_absolute || flags & 4 != 0,
            };
            player::start_pixel_pan(game, x, y, speed, pan);
        }
    }
    if waits {
        // For all that is left of this and earlier commands
        let frames = game.player.pan_wait(&game.env);
        game.interpreter_mut(id).state.wait_time = frames;
    }
    true
}

/// `CommandShowBattleAnimation`
pub fn command_show_battle_animation(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let mut target_id = com.param(1);
    if get_character(game, id, target_id, "ShowBattleAnimation").is_none() {
        return true;
    }
    if target_id == character::CHAR_THIS_EVENT {
        target_id = this_event_id(game, id);
    }
    let global = com.param(3) > 0;
    let frames = screen::show_battle_animation(game, com.param(0), target_id, global, 0);
    if com.param(2) > 0 {
        game.interpreter_mut(id).state.wait_time = frames;
    }
    true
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

/// Tenths of a second in frames
/// `tenths * 60 / 10` as the original is compiled: it multiplies by 6 (see `setup_wait`)
fn frames(tenths: i32) -> i32 {
    tenths.wrapping_mul(6)
}

/// `CommandTintScreen`
pub fn command_tint_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let tenths = com.param(4);
    let tint = [0, 1, 2, 3].map(|index| com.param(index));
    game.screen.tint_screen(tint, frames(tenths));
    if com.param(5) != 0 {
        game.interpreter_mut(id).setup_wait(tenths);
    }
    true
}

/// `CommandFlashScreen`
pub fn command_flash_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let color = [0, 1, 2].map(|index| com.param(index));
    let (saturation, tenths) = (com.param(3), com.param(4));
    let kind = if game.env.is_rpg2k3_commands() {
        com.param(6)
    } else {
        0
    };
    match kind {
        0 => {
            (game.screen).flash_once(color, saturation, frames(tenths));
            if com.param(5) != 0 {
                game.interpreter_mut(id).setup_wait(tenths);
            }
        }
        1 => (game.screen).flash_begin(color, saturation, frames(tenths)),
        2 => game.screen.flash_end(),
        _ => {}
    }
    true
}

/// `CommandShakeScreen`
pub fn command_shake_screen(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let (strength, speed, tenths) = (com.param(0), com.param(1), com.param(2));
    let kind = if game.env.is_rpg2k3_commands() {
        com.param(4)
    } else {
        0
    };
    match kind {
        0 if tenths > 0 => {
            (game.screen).shake_once(strength, speed, frames(tenths));
            if com.param(3) != 0 {
                game.interpreter_mut(id).setup_wait(tenths);
            }
        }
        1 => game.screen.shake_begin(strength, speed),
        0 | 2 => game.screen.shake_end(),
        _ => {}
    }
    true
}

/// `CommandWeatherEffects`
pub fn command_weather_effects(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let mut kind = com.param(0);
    // RPG Maker 2000 has only rain and snow
    if !game.env.is_rpg2k3_commands() && kind > screen::SNOW {
        kind = 0;
    }
    screen::set_weather_effect(game, kind, com.param(1).min(2));
    true
}
