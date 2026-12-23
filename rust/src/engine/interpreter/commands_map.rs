//! Commands for the map and places.

use super::command::Command;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::message;
use crate::engine::player::{TeleportTarget, TeleportType};

/// `CommandRecallToLocation`
pub fn command_recall_to_location(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let place = [0, 1, 2].map(|index| game.variables.get(com.param(index)));
    teleport(game, id, place, None)
}

/// `CommandTeleport`
pub fn command_teleport(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let place = [0, 1, 2].map(|index| com.param(index));
    let has_direction = com.param_count() > 3 && game.env.is_rpg2k3_commands();
    let direction = has_direction.then(|| com.param(3) - 1);
    let direction = direction.filter(|direction| *direction >= 0);
    teleport(game, id, place, direction)
}

fn teleport(
    game: &mut Game,
    id: InterpreterId,
    [map_id, x, y]: [i32; 3],
    direction: Option<i32>,
) -> bool {
    if message::is_message_active(game) {
        return false;
    }
    let main_flag = game.interpreter(id).main_flag;
    game.player.reserve_teleport(TeleportTarget {
        map_id,
        x,
        y,
        direction,
        kind: if main_flag {
            TeleportType::Foreground
        } else {
            TeleportType::Parallel
        },
    });
    // Parallel events go on until the end of the frame
    if !main_flag {
        return true;
    }
    let interpreter = game.interpreter_mut(id);
    interpreter.set_index(interpreter.index() + 1);
    false
}

/// `CommandMemorizeLocation`
pub fn command_memorize_location(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandStoreTerrainID`
pub fn command_store_terrain_id(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandStoreEventID`
pub fn command_store_event_id(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandChangeMapTileset`
pub fn command_change_map_tileset(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandChangePBG`
pub fn command_change_pbg(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandChangeEncounterSteps`
pub fn command_change_encounter_steps(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}

/// `CommandTileSubstitution`
pub fn command_tile_substitution(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Map and screen")
}
