//! Commands for pictures.

use super::command::Command;
use super::shared::*;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::pictures::{self, MoveParams, Params, ShowParams};
use crate::engine::{message, output};
use crate::lcf::SavePicture;

/// Until the English versions a message stops the commands for pictures.
fn waits_for_message(game: &Game) -> bool {
    !game.env.is_english() && !game.env.is_patch_unlock_pics() && message::is_message_active(game)
}

/// The PicPointer patch, which is always on: numbers above 10000 mean variables.
fn pointed_id(game: &Game, id: i32) -> i32 {
    let variable = match id {
        50001.. => id - 50000,
        10001.. => id - 10000,
        _ => return id,
    };
    match game.variables.get(variable) {
        new_id @ 1.. => {
            output::debug(format_args!(
                "PicPointer: ID {id} replaced with ID {new_id}"
            ));
            new_id
        }
        _ => id,
    }
}

/// `AdjustParams`
fn adjust_params(game: &Game, params: &mut Params) {
    let pointed = |what: &str, value: &mut i32| {
        let is_pointer = *value > 10000;
        if is_pointer {
            let new = game.variables.get(*value - 10000);
            output::debug(format_args!(
                "PicPointer: {what} {value} replaced with {new}"
            ));
            *value = new;
        }
        is_pointer
    };
    if pointed("Zoom", &mut params.magnify_width) {
        params.magnify_height = params.magnify_width;
    }
    pointed("Top transparency", &mut params.top_trans);
    pointed("Bottom transparency", &mut params.bottom_trans);
}

/// `ReplaceName`: a number in the place of the last characters.
fn replace_name(game: &Game, name: &str, value: i32, digits: i32) -> String {
    let length = name.chars().count();
    // A negative number replaces nothing, but the value is added
    let digits = match usize::try_from(digits) {
        Ok(digits) if digits > length || digits == 0 => return name.to_owned(),
        digits => digits.unwrap_or(0),
    };
    let mut new_name: String = name.chars().take(length - digits).collect();
    let value = value.to_string();
    new_name.extend(std::iter::repeat_n('0', digits.saturating_sub(value.len())));
    new_name += &value;
    if !game.env.is_rpg2k3e_commands() {
        output::debug(format_args!(
            "PicPointer: File {name} replaced with {new_name}"
        ));
    }
    new_name
}

/// The limits that both commands have for their values.
fn sanitize(params: &mut Params) {
    for magnify in [&mut params.magnify_width, &mut params.magnify_height] {
        *magnify = (*magnify).clamp(0, 2000);
    }
    for transparency in [&mut params.top_trans, &mut params.bottom_trans] {
        *transparency = (*transparency).clamp(0, 100);
    }
}

/// What both commands have in the same place.
fn common_params(game: &Game, com: &Command) -> Params {
    // The Maniac patch has the origin in the upper bits
    let position_mode = maniac_bitmask(game, com.param(1), 0xFF);
    Params {
        position_x: value_or_variable(game, position_mode, com.param(2)),
        position_y: value_or_variable(game, position_mode, com.param(3)),
        magnify_width: com.param(5),
        magnify_height: com.param(5),
        top_trans: com.param(6),
        red: com.param(8),
        green: com.param(9),
        blue: com.param(10),
        saturation: com.param(11),
        effect_mode: com.param(12),
        effect_power: com.param(13),
        ..Default::default()
    }
}

/// Zoom and transparency can be variables since RPG Maker 2003 1.12. With the Maniac patch the
/// height has its own zoom in the parameter `height_index`, and one digit of `mode` is for colors.
fn read_extended_params(
    game: &Game,
    com: &Command,
    params: &mut Params,
    mode: i32,
    height_index: usize,
) {
    let maniac = game.env.is_patch_maniac();
    if maniac {
        for color in [
            &mut params.red,
            &mut params.green,
            &mut params.blue,
            &mut params.saturation,
        ] {
            *color = value_or_variable_digit(game, mode, 3, *color);
        }
    }
    let mode = com.param(20);
    params.magnify_width = value_or_variable_digit(game, mode, 0, params.magnify_width);
    params.magnify_height = if maniac && com.param_count() > height_index && mode >= 16 {
        value_or_variable_digit(game, mode >> 1, 1, com.param(height_index))
    } else {
        params.magnify_width
    };
    params.top_trans = value_or_variable(game, com.param(21), params.top_trans);
}

/// The Maniac patch: blending, flipping and origin from `flags`, and the angle of the effect
/// with a divisor.
fn read_maniac_params(
    game: &Game,
    com: &Command,
    params: &mut Params,
    flags: i32,
    (angle_mode, divisor_index): (i32, usize),
) {
    // `Bitmap::BlendMode`: multiply, additive, overlay
    params.blend_mode = [0, 5, 4, 6][(flags & 3) as usize];
    params.flip_x = flags & 16 != 0;
    params.flip_y = flags & 32 != 0;
    params.origin = com.param(1) >> 8;
    if params.effect_mode == SavePicture::EFFECT_MANIAC_FIXED_ANGLE {
        let power = value_or_variable_digit(game, angle_mode, 0, params.effect_power);
        let divisor = value_or_variable_digit(game, angle_mode, 1, com.param(divisor_index));
        params.effect_power = match divisor {
            0 => power,
            _ => power.wrapping_div(divisor),
        };
    }
}

/// `CommandShowPicture`
pub fn command_show_picture(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if waits_for_message(game) {
        return false;
    }
    let env = &game.env;
    let maniac = env.is_patch_maniac();
    let variable = |id| game.variables.get(id);
    let mut picture_id = com.param(0);
    let mut show = ShowParams {
        params: common_params(game, com),
        name: com.string.to_owned(),
        fixed_to_map: com.param(4) > 0,
        use_transparent_color: com.param(7) > 0,
        ..Default::default()
    };
    let params = &mut show.params;
    if com.param_count() > 14 {
        // The Maniac patch has flags in the upper bits
        params.bottom_trans = maniac_bitmask(game, com.param(14), 0xFF);
    } else if env.is_rpg2k3() && !env.is_rpg2k3_e() {
        // A map of RPG Maker 2000
        params.bottom_trans = params.top_trans;
    }

    // RPG Maker 2003 1.12 with 30 parameters
    if com.param_count() > 16 && (env.is_rpg2k3e_commands() || maniac) {
        let mode = com.param(17);
        if maniac {
            picture_id = value_or_variable_digit(game, mode, 0, picture_id);
            show.name = command_string_or_variable_bitfield(game, com, 17, 2, 30).to_owned();
        } else {
            picture_id = value_or_variable(game, mode, picture_id);
        }
        if com.param(19) != 0 {
            show.name = replace_name(game, &show.name, variable(com.param(19)), com.param(18));
        }
        read_extended_params(game, com, params, mode, 31);
        if com.param(22) > 0 {
            show.spritesheet_cols = com.param(22);
            show.spritesheet_rows = com.param(23);
            if com.param(24) == 2 {
                show.spritesheet_speed = com.param(25);
                show.spritesheet_play_once = com.param(26) != 0;
            } else {
                // The command counts from 1
                let frame = value_or_variable(game, com.param(24), com.param(25));
                show.spritesheet_frame = frame.wrapping_sub(1);
            }
        }
        show.map_layer = com.param(27);
        show.battle_layer = com.param(28);
        show.flags = com.param(29);
        if maniac {
            read_maniac_params(game, com, params, com.param(14) >> 8, (com.param(16), 15));
        }
    }

    // `AdjustShowParams`
    if picture_id >= 50000 {
        let number = variable(picture_id - 50000 + 1);
        if number >= 0 {
            show.name = replace_name(game, &show.name, number, 4);
        }
    }
    let picture_id = pointed_id(game, picture_id);
    adjust_params(game, params);

    sanitize(params);
    if picture_id <= 0 {
        game.error(format_args!(
            "ShowPicture: Requested invalid picture id ({picture_id})"
        ));
        return false;
    }
    pictures::show(game, picture_id, &show);
    true
}

/// `CommandMovePicture`
pub fn command_move_picture(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if waits_for_message(game) {
        return false;
    }
    let env = &game.env;
    let maniac = env.is_patch_maniac();
    let mut picture_id = com.param(0);
    let mut params = common_params(game, com);
    let mut duration = com.param(14);
    // The other bits of the Maniac patch do nothing in the original either
    let wait = maniac_bitmask(game, com.param(15), 1) != 0;

    if env.is_rpg2k() || env.is_rpg2k3_e() || maniac {
        // RPG Maker 2003 1.12 with 22 parameters
        if com.param_count() > 17 && (env.is_rpg2k3e_commands() || maniac) {
            let mode = maniac_bitmask(game, com.param(17), 0xFF);
            picture_id = value_or_variable(game, mode, picture_id);
            // Sic: here negative numbers have no digits
            read_extended_params(game, com, &mut params, com.param(17).max(0), 18);
        }
        params.bottom_trans = params.top_trans;
        if maniac && com.param_count() > 16 {
            if com.param_count() > 17 {
                duration = value_or_variable_digit(game, com.param(17), 2, duration);
            }
            let angle = (com.param(4), 7);
            read_maniac_params(game, com, &mut params, com.param(16) >> 8, angle);
        }
    } else {
        // Only RPG Maker 2003 before 1.10 has it; maps of RPG Maker 2000 do not
        params.bottom_trans = match com.param_count() {
            17.. => com.param(16),
            _ => params.top_trans,
        };
    }

    // `AdjustMoveParams`
    let picture_id = pointed_id(game, picture_id);
    adjust_params(game, &mut params);
    if duration > 10000 {
        let new = game.variables.get(duration - 10000);
        output::debug(format_args!(
            "PicPointer: Move duration {duration} replaced with {new}"
        ));
        duration = new;
    }

    sanitize(&mut params);
    duration = duration.clamp(if maniac { -10000 } else { 0 }, 10000);
    if picture_id <= 0 {
        game.error(format_args!(
            "MovePicture: Requested invalid picture id ({picture_id})"
        ));
        return false;
    }
    pictures::move_(game, picture_id, &MoveParams { params, duration });
    if wait {
        game.interpreter_mut(id).setup_wait(duration);
    }
    true
}

/// `CommandErasePicture`
pub fn command_erase_picture(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if waits_for_message(game) {
        return false;
    }
    let picture_id = com.param(0);
    let (first, last) = if com.param_count() > 1 && game.env.is_rpg2k3e_commands() {
        let maniac = game.env.is_patch_maniac();
        let variables = &game.variables;
        match com.param(1) {
            mode @ (0 | 1) => {
                let picture_id = value_or_variable(game, mode, picture_id);
                (picture_id, picture_id)
            }
            2 => (picture_id, com.param(2)),
            3 if maniac => {
                let has_last = com.param_count() > 2;
                let first = variables.get(picture_id);
                (
                    first,
                    if has_last {
                        variables.get(com.param(2))
                    } else {
                        0
                    },
                )
            }
            4 if maniac => {
                let picture_id = variables.get_indirect(picture_id);
                (picture_id, picture_id)
            }
            5 if maniac => (1, i32::MAX),
            _ => return true,
        }
    } else {
        let picture_id = pointed_id(game, picture_id);
        (picture_id, picture_id)
    };
    if first <= 0 && first <= last {
        game.error(format_args!(
            "ErasePicture: Requested invalid picture id ({first})"
        ));
        return false;
    }
    pictures::erase_range(game, first, last);
    true
}
