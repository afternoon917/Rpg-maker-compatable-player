//! Commands for the map and places.

use super::command::Command;
use super::shared::{
    command_string_or_variable_bitfield, value_or_variable, value_or_variable_bitfield,
};
use super::{on_variable_changed, set_variable};
use crate::engine::game::{Game, InterpreterId};
use crate::engine::parallax::{self, Params};
use crate::engine::player::{TeleportTarget, TeleportType};
use crate::engine::variables::Op;
use crate::engine::view::spriteset_map;
use crate::engine::{map, message, passability};

/// `CommandRecallToLocation`
pub fn command_recall_to_location(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let place = [0, 1, 2].map(|index| game.variables.get(com.param(index)));
    teleport(game, id, place, None)
}

/// `CommandTeleport`
pub fn command_teleport(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let place = [0, 1, 2].map(|index| com.param(index));
    let has_direction = com.param_count() > 3 && game.env.is_rpg2k3_commands();
    // The original keeps it in 16 bits
    let direction = has_direction.then(|| i32::from(com.param(3).wrapping_sub(1) as i16));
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
    game.interpreter_mut(id).go_behind_command();
    false
}

/// `CommandMemorizeLocation`
pub fn command_memorize_location(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let player = &game.player.data.base;
    let place = [player.map_id, player.position_x, player.position_y];
    let variables = [0, 1, 2].map(|index| com.param(index));
    for (id, value) in variables.into_iter().zip(place) {
        game.variables.op(id, Op::Set, value);
        game.map.set_need_refresh_for_var_change(id);
    }
    // Patches answer when all three are there
    for id in variables {
        on_variable_changed(game, id);
    }
    true
}

/// The place that the first three parameters name
fn place(game: &Game, com: &Command) -> (i32, i32) {
    let [x, y] = [1, 2].map(|index| value_or_variable(game, com.param(0), com.param(index)));
    (x, y)
}

/// `CommandStoreTerrainID`
pub fn command_store_terrain_id(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let (x, y) = place(game, com);
    let terrain = passability::terrain_tag(game, x, y);
    set_variable(game, com.param(3), terrain);
    true
}

/// `CommandStoreEventID`
pub fn command_store_event_id(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let (x, y) = place(game, com);
    let event = game.map.event_at(x, y, false);
    let event_id = event.map_or(0, |index| game.event(index).data.id);
    set_variable(game, com.param(3), event_id);
    true
}

/// `CommandChangeMapTileset`
pub fn command_change_map_tileset(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let chipset_id = value_or_variable_bitfield(game, com, 1, 0, 0);
    if chipset_id != game.map.chipset {
        map::set_chipset(game, chipset_id);
        spriteset_map::chipset_updated(game);
    }
    true
}

/// `CommandChangePBG`
pub fn command_change_pbg(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let name = command_string_or_variable_bitfield(game, com, 6, 0, 7).to_owned();
    let params = Params {
        name: &name,
        scroll_horz: com.param(0) != 0,
        scroll_vert: com.param(1) != 0,
        scroll_horz_auto: com.param(2) != 0,
        scroll_horz_speed: value_or_variable_bitfield(game, com, 6, 4, 3),
        scroll_vert_auto: com.param(4) != 0,
        scroll_vert_speed: value_or_variable_bitfield(game, com, 6, 6, 5),
    };
    parallax::change_bg(game, &params);
    true
}

/// `CommandChangeEncounterSteps`
pub fn command_change_encounter_steps(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    map::set_encounter_steps(game, com.param(0));
    true
}

/// `CommandTileSubstitution`
pub fn command_tile_substitution(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let (old_id, new_id) = (com.param(1), com.param(2));
    if com.param(0) != 0 {
        map::substitute_up(game, old_id, new_id);
    } else {
        map::substitute_down(game, old_id, new_id);
    }
    true
}
