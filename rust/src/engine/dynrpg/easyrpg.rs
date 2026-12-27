//! Functions that the EasyRPG Player has itself (`@easyrpg_...`): `src/dynrpg_easyrpg.cpp`.
//! `@call` is in `invoke_function`.

use super::{Call, Plugin};
use crate::engine::game::Game;
use crate::engine::{output, save as saved_game};

pub const IDENTIFIER: &str = "EasyRpgPlugin";

/// False if the function is not one of this plugin.
pub fn invoke(plugins: &[Plugin], game: &mut Game, call: &Call) -> bool {
    match call.function {
        "easyrpg_output" => write_message(game, call),
        "easyrpg_add" => add(plugins, game, call),
        _ => return false,
    }
    true
}

/// `EasyOput`: a message for the log or, as `info` or `warning`, for the screen.
fn write_message(game: &mut Game, call: &Call) {
    let call = Call {
        function: "output",
        ..*call
    };
    let Some((mode, _)) = call.args::<(&str, &str)>(0) else {
        return;
    };
    // Also after a wrong reference: then the message is empty
    let message = call.text_with_args(1).unwrap_or_default();
    let message = format_args!("{message}");
    match mode.to_ascii_lowercase().as_str() {
        "debug" => output::debug(message),
        "info" => output::info(message),
        "warning" => output::warning(message),
        "error" => game.error(message),
        _ => {}
    }
}

/// `EasyAdd`: a variable becomes the sum of the numbers.
fn add(plugins: &[Plugin], game: &mut Game, call: &Call) {
    let Some((variable, mut sum)) = call.args::<(i32, i32)>(0) else {
        return;
    };
    for index in 2..call.args.len() {
        let Some((number,)) = call.skip(index).args::<(i32,)>(0) else {
            return;
        };
        sum = sum.wrapping_add(number);
    }
    // It is none of the plugins of DynRPG, so those are told
    super::on_set_variable(plugins, &mut game.variables, variable, sum);
    super::set_variable(game, variable, sum);
    game.map.set_need_refresh_for_var_change(variable);
}

pub fn load(data: &[u8]) {
    match data.first_chunk() {
        Some(version) => output::debug(format_args!(
            "DynRpg Savegame version {}",
            u32::from_le_bytes(*version)
        )),
        None => output::warning(format_args!("EasyRpgPlugin: Bad savegame data")),
    }
}

pub fn save() -> Vec<u8> {
    saved_game::VERSION.to_le_bytes().to_vec()
}
