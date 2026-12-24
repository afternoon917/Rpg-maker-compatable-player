//! Going on with a saved game: `Player::LoadSavegame` of `src/player.cpp`.

use super::game::Game;
use super::scene::{self, SceneKind, SceneRequest};
use super::transition::{self, Type};
use super::view::logo;
use super::{map, output, party, player, program, save, screen, system};
use crate::lcf::{EventPage, Save};
use std::mem::take;

/// `name` is that of the file, `id` its number.
pub fn load_savegame(game: &mut Game, name: &str, id: i32) {
    output::debug(format_args!("Loading Save {name}"));
    // M6: a command of the Maniac patch loads it while the map goes on
    system::bgm_fade(game, 800, false);
    // Before a saved game with another system graphic changes the scene that is shown
    transition::init_erase(game, Type::FadeOut, Some(6));
    if game.scenes.contains(SceneKind::Title) {
        game.scenes.restart_title = true;
    }

    let bytes = game.files.save.open(name);
    let Ok(bytes) = bytes.and_then(|file| file.into_bytes()) else {
        game.error(format_args!("Error loading {name}"));
        return;
    };
    let mut save = match Save::read(&bytes, game.env.encoding) {
        Ok(save) => save,
        Err(error) => {
            game.error(format_args!("{error}"));
            return;
        }
    };
    check_version(&mut save);

    scene::pop_until(game, SceneKind::Title);
    let map_id = save.party_location.base.map_id;
    set_objects(game, &mut save);
    system::reload_system_graphic(game);
    map::dispose(game);
    let Some(map) = map::load_map_file(game, map_id) else {
        return;
    };
    map::setup_from_save(game, map, save);
    // `RuntimePatches::OnLoadSavegame`
    program::set_has_savegame(game);

    scene::push(game, SceneRequest::Map { from_save_id: id });
}

fn check_version(save: &mut Save) {
    let version = save.easyrpg_data.version;
    let digit = |unit: i32| version / unit % 10;
    let engine = match version {
        0 => "RPG_RT or EasyRPG Player Pre-0.6.0".to_owned(),
        10000.. => "Unknown Engine".to_owned(),
        _ => {
            let version = format!("{}.{}.{}", digit(1000), digit(100), digit(10));
            match digit(1) {
                last @ 1.. => format!("EasyRPG Player {version}.{last}"),
                _ => format!("EasyRPG Player {version}"),
            }
        }
    };
    output::debug(format_args!("Savegame version {version} ({engine})"));
    if version > save::VERSION {
        output::warning(format_args!(
            "This savegame was created with {engine} which is newer than the current version of \
            EasyRPG Player ({})",
            logo::VERSION
        ));
    }
    if version == 0 {
        // Old versions of EasyRPG wrote another number
        for character in [
            &mut save.party_location.base,
            &mut save.boat_location.base,
            &mut save.ship_location.base,
            &mut save.airship_location.base,
        ] {
            character.animation_type = EventPage::ANIM_TYPE_NON_CONTINUOUS;
        }
    }
}

/// All but the map. The order matters: the first actor is the graphic of the player.
fn set_objects(game: &mut Game, save: &mut Save) {
    let env = &game.env;
    game.switches.set_data(take(&mut save.system.switches));
    game.variables.set_data(take(&mut save.system.variables));
    game.strings
        .set_save_data(take(&mut save.system.maniac_strings));
    game.system.data = take(&mut save.system);
    game.actors.set_save_data(env, take(&mut save.actors));
    party::setup_from_save(game, take(&mut save.inventory));
    screen::set_save_data(game, take(&mut save.screen));
    game.pictures.set_save_data(take(&mut save.pictures));
    // Those of the game that was left
    game.view.pictures.clear();
    game.targets.set_save_data(take(&mut save.targets));
    player::set_save_data(game, take(&mut save.party_location));
    // M6: the windows of the Maniac patch
}
