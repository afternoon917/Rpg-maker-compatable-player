//! Commands for music, sounds, system graphics and permissions.

use super::command::Command;
use super::shared::*;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::output;
use crate::engine::system::{self, Bgm, Sfx, SystemTransition};
use crate::lcf::{Music, Sound};

/// `CommandPlayBGM`
pub fn command_play_bgm(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = |shift, index| value_or_variable_bitfield(game, com, 4, shift, index);
    let music = Music {
        name: command_string_or_variable_bitfield(game, com, 4, 0, 5).into(),
        fadein: value(1, 0),
        volume: value(2, 1),
        tempo: value(3, 2),
        balance: value(4, 3),
    };
    system::bgm_play(game, &music);
    true
}

/// `CommandFadeOutBGM`
pub fn command_fade_out_bgm(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    system::bgm_fade(game, com.param(0), false);
    true
}

/// `CommandPlaySound`
pub fn command_play_sound(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = |shift, index| value_or_variable_bitfield(game, com, 3, shift, index);
    let sound = Sound {
        name: command_string_or_variable_bitfield(game, com, 3, 0, 4).into(),
        volume: value(1, 0),
        tempo: value(2, 1),
        balance: value(3, 2),
    };
    system::se_play(game, &sound, true);
    true
}

/// `CommandChangeSystemBGM`
pub fn command_change_system_bgm(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = |shift, index| value_or_variable_bitfield(game, com, 5, shift, index);
    let music = Music {
        name: command_string_or_variable_bitfield(game, com, 5, 0, 6).into(),
        fadein: value(1, 1),
        volume: value(2, 2),
        tempo: value(3, 3),
        balance: value(4, 4),
    };
    match Bgm::from_number(com.param(0)) {
        Some(which) => game.system.set_system_bgm(&game.env, which, music),
        // The original says nothing, so it is only for the log
        None => output::debug(format_args!(
            "SetSystemBGM: Invalid context {}",
            com.param(0)
        )),
    }
    true
}

/// `CommandChangeSystemSFX`
pub fn command_change_system_sfx(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let value = |shift, index| value_or_variable_bitfield(game, com, 4, shift, index);
    let sound = Sound {
        name: command_string_or_variable_bitfield(game, com, 4, 0, 5).into(),
        volume: value(1, 1),
        tempo: value(2, 2),
        balance: value(3, 3),
    };
    match Sfx::from_number(com.param(0)) {
        Some(which) => game.system.set_system_se(&game.env, which, sound),
        None => output::debug(format_args!(
            "SetSystemSE: Invalid context {}",
            com.param(0)
        )),
    }
    true
}

/// `CommandChangeSystemGraphics`
pub fn command_change_system_graphics(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let name = command_string_or_variable_bitfield(game, com, 2, 0, 3).to_owned();
    system::set_system_graphic(game, &name, com.param(0), com.param(1));
    true
}

/// `CommandChangeScreenTransitions`
pub fn command_change_screen_transitions(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    match SystemTransition::from_number(com.param(0)) {
        Some(which) => game.system.set_transition(&game.env, which, com.param(1)),
        None => output::debug(format_args!("SetTransition: Invalid type {}", com.param(0))),
    }
    true
}

/// `CommandMemorizeBGM`
pub fn command_memorize_bgm(game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    system::memorize_bgm(game);
    true
}

/// `CommandPlayMemorizedBGM`
pub fn command_play_memorized_bgm(game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    system::play_memorized_bgm(game);
    true
}

/// `CommandTeleportTargets`
pub fn command_teleport_targets(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let map_id = com.param(1);
    if com.param(0) != 0 {
        game.targets.remove_teleport_target(map_id);
        return true;
    }
    let (x, y) = (com.param(2), com.param(3));
    let (switch_on, switch_id) = (com.param(4) != 0, com.param(5));
    game.targets
        .add_teleport_target(map_id, x, y, switch_on, switch_id);
    true
}

/// `CommandChangeTeleportAccess`
pub fn command_change_teleport_access(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    game.system.data.teleport_allowed = com.param(0) != 0;
    true
}

/// `CommandEscapeTarget`
pub fn command_escape_target(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let (map_id, x, y) = (com.param(0), com.param(1), com.param(2));
    let (switch_on, switch_id) = (com.param(3) != 0, com.param(4));
    game.targets
        .set_escape_target(map_id, x, y, switch_on, switch_id);
    true
}

/// `CommandChangeEscapeAccess`
pub fn command_change_escape_access(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    game.system.data.escape_allowed = com.param(0) != 0;
    true
}

/// `CommandChangeSaveAccess`
pub fn command_change_save_access(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    game.system.data.save_allowed = com.param(0) != 0;
    true
}

/// `CommandChangeMainMenuAccess`
pub fn command_change_main_menu_access(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    game.system.data.menu_allowed = com.param(0) != 0;
    true
}
