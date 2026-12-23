//! Who can go where: the part of `src/game_map.cpp` from `IsValid` to `GetTerrainTag`.

use super::character;
use super::event;
use super::game::{CharId, Game};
use super::map::{self, Map};
use super::map_data::*;
use super::vehicle::{self, VehicleType};
use super::{output, player};
use crate::lcf::{self, EventPage, Terrain};

fn passable_mask(old_x: i32, old_y: i32, new_x: i32, new_y: i32) -> i32 {
    let mut bit = 0;
    if new_x > old_x {
        bit |= passable::RIGHT;
    }
    if new_x < old_x {
        bit |= passable::LEFT;
    }
    if new_y > old_y {
        bit |= passable::DOWN;
    }
    if new_y < old_y {
        bit |= passable::UP;
    }
    bit
}

/// The entry of a table of passages; 0 for the tile numbers that a graphic of an event can
/// have by mistake, where the original reads out of range.
fn passage(passages: &[u8], tile_id: i32) -> i32 {
    let index = usize::try_from(tile_id).unwrap_or(usize::MAX);
    passages.get(index).copied().unwrap_or(0).into()
}

/// The upper tile with its substitution.
fn upper_tile(map: &Map, tile_index: usize) -> i32 {
    let tile_id = i32::from(map.data.upper_layer[tile_index]) - BLOCK_F;
    substitute(&map.info.upper_tiles, tile_id)
}

fn substitute(tiles: &[u8], tile_id: i32) -> i32 {
    let index = usize::try_from(tile_id).unwrap_or(usize::MAX);
    tiles.get(index).map_or(tile_id, |tile| i32::from(*tile))
}

fn would_collide(game: &Game, id: CharId, other_id: CharId, self_conflict: bool) -> bool {
    let (this, other) = (game.character(id), game.character(other_id));
    if this.through || other.through || this.flying || other.flying {
        return false;
    }
    if !this.active || !other.active {
        return false;
    }
    if matches!((id, other_id), (CharId::Event(_), CharId::Event(_)))
        && (this.overlap_forbidden || other.overlap_forbidden)
    {
        return true;
    }
    (other.layer == EventPage::LAYERS_SAME && self_conflict) || this.layer == other.layer
}

/// Whether to ask only (`CheckWay`) or to let the others move away first (`MakeWay`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Check,
    Make,
}

fn collides(
    game: &mut Game,
    (x, y): (i32, i32),
    id: CharId,
    other: CharId,
    self_conflict: bool,
    mode: Mode,
) -> bool {
    if id == other || !character::is_in_position(game, other, x, y) {
        return false;
    }
    if mode == Mode::Make {
        match other {
            CharId::Player => player::update(game),
            CharId::Vehicle(which) => vehicle::update(game, which),
            // An operation for the scene stays in the interpreter, as in the original
            CharId::Event(index) => {
                event::update(game, index, false);
            }
        }
        if !character::is_in_position(game, other, x, y) {
            return false;
        }
    }
    would_collide(game, id, other, self_conflict)
}

/// `Game_Map::MakeWay`. For the player call `character::make_way`.
pub fn make_way(game: &mut Game, id: CharId, from_x: i32, from_y: i32, x: i32, y: i32) -> bool {
    check_or_make_way(game, id, (from_x, from_y), (x, y), true, &[], Mode::Make)
}

/// `Game_Map::CheckWay`: like `make_way`, but nothing changes.
pub fn check_way(
    game: &mut Game,
    id: CharId,
    from: (i32, i32),
    to: (i32, i32),
    check_events_and_vehicles: bool,
    ignored_events: &[i32],
) -> bool {
    let check = check_events_and_vehicles;
    check_or_make_way(game, id, from, to, check, ignored_events, Mode::Check)
}

fn check_or_make_way(
    game: &mut Game,
    id: CharId,
    from: (i32, i32),
    to: (i32, i32),
    check_events_and_vehicles: bool,
    ignored_events: &[i32],
    mode: Mode,
) -> bool {
    // The directions before the positions go around a looping map
    let bit_from = passable_mask(from.0, from.1, to.0, to.1);
    let bit_to = passable_mask(to.0, to.1, from.0, from.1);
    let to = (game.map.round_x(to.0), game.map.round_y(to.1));
    if !game.map.is_valid(to.0, to.1) {
        return false;
    }

    let this = game.character(id);
    if this.through {
        return true;
    }
    let vehicle = match id {
        CharId::Vehicle(which) => Some(which),
        _ => None,
    };
    let mut self_conflict = false;
    if !this.jumping {
        let tile_id = this.tile_id();
        if this.layer == EventPage::LAYERS_BELOW && tile_id != 0 {
            self_conflict = passage(&game.map.passages_up, tile_id) & bit_from == 0;
        }
        // Vehicles can always leave their tile. The start can be outside of the map.
        let (from_x, from_y) = (game.map.round_x(from.0), game.map.round_y(from.1));
        if vehicle.is_none()
            && !is_passable_tile(game, Some(id), bit_from, from_x, from_y, true, true)
        {
            return false;
        }
    }

    if vehicle != Some(VehicleType::Airship) && check_events_and_vehicles {
        for index in 0..game.map.events.len() {
            // Most events are somewhere else
            let event = &game.event(index).data;
            if !event.base.is_in_position(to.0, to.1) || ignored_events.contains(&event.id) {
                continue;
            }
            if collides(game, to, id, CharId::Event(index), self_conflict, mode) {
                return false;
            }
        }
        if game.player.vehicle_type().is_none()
            && collides(game, to, id, CharId::Player, self_conflict, mode)
        {
            return false;
        }
        for which in VehicleType::ALL {
            if which == VehicleType::Airship && id == CharId::Player {
                continue;
            }
            if game.vehicle(which).data.base.map_id == game.map_id()
                && collides(game, to, id, CharId::Vehicle(which), self_conflict, mode)
            {
                return false;
            }
        }
    }

    let bit = if game.character(id).jumping {
        passable::DOWN | passable::UP | passable::LEFT | passable::RIGHT
    } else {
        bit_to
    };
    let check = check_events_and_vehicles;
    is_passable_tile(game, Some(id), bit, to.0, to.1, check, true)
}

pub fn can_land_airship(game: &Game, x: i32, y: i32) -> bool {
    let map = &game.map;
    let Some(tile_index) = map.tile_index(x, y) else {
        return false;
    };
    let Some(terrain) = terrain(game, x, y) else {
        output::warning(format_args!(
            "CanLandAirship: Invalid terrain at ({x}, {y})"
        ));
        return false;
    };
    if !terrain.airship_land {
        return false;
    }
    if (map.events.iter()).any(|event| {
        let character = &event.data.base;
        character.is_in_position(x, y) && character.active && event.page.is_some()
    }) {
        return false;
    }
    if [VehicleType::Boat, VehicleType::Ship]
        .iter()
        .any(|which| character::is_in_position(game, CharId::Vehicle(*which), x, y))
    {
        return false;
    }
    let bit = passable::DOWN | passable::RIGHT | passable::LEFT | passable::UP;
    is_passable_lower_tile(map, bit, tile_index)
        && passage(&map.passages_up, upper_tile(map, tile_index)) & bit != 0
}

/// Whether the player can leave towards a boat or ship at `x`, `y`.
pub fn can_embark_ship(game: &Game, x: i32, y: i32) -> bool {
    let player = &game.player.data.base;
    let (from_x, from_y) = (player.position_x, player.position_y);
    let bit = passable_mask(from_x, from_y, x, y);
    is_passable_tile(game, Some(CharId::Player), bit, from_x, from_y, true, true)
}

pub fn can_disembark_ship(game: &Game, x: i32, y: i32) -> bool {
    if !game.map.is_valid(x, y) {
        return false;
    }
    if (game.map.events.iter()).any(|event| {
        let character = &event.data.base;
        character.is_in_position(x, y)
            && character.layer == EventPage::LAYERS_SAME
            && character.active
            && event.page.is_some()
    }) {
        return false;
    }
    let player = &game.player.data.base;
    let bit = passable_mask(x, y, player.position_x, player.position_y);
    is_passable_tile(game, None, bit, x, y, true, true)
}

fn is_passable_lower_tile(map: &Map, bit: i32, tile_index: usize) -> bool {
    let chip_id = i32::from(map.data.lower_layer[tile_index]);
    let mut tile_id = 0;
    if chip_id >= BLOCK_E {
        tile_id = substitute(&map.info.lower_tiles, chip_id - BLOCK_E) + BLOCK_E_INDEX;
    } else if chip_id >= BLOCK_D {
        tile_id = (chip_id - BLOCK_D) / BLOCK_D_STRIDE + BLOCK_D_INDEX;
        let autotile_id = (chip_id - BLOCK_D) % BLOCK_D_STRIDE;
        if passage(&map.passages_down, tile_id) & passable::WALL != 0
            && matches!(autotile_id, 20..=23 | 33..=37 | 42 | 43 | 45 | 46)
        {
            return true;
        }
    } else if chip_id >= BLOCK_C {
        tile_id = (chip_id - BLOCK_C) / BLOCK_C_STRIDE + BLOCK_C_INDEX;
    } else if chip_id >= 0 {
        tile_id = chip_id / BLOCK_B_STRIDE;
    }
    passage(&map.passages_down, tile_id) & bit != 0
}

/// `IsPassableTile`; `id` is who wants to go there, if anyone.
pub fn is_passable_tile(
    game: &Game,
    id: Option<CharId>,
    bit: i32,
    x: i32,
    y: i32,
    check_events_and_vehicles: bool,
    check_map_geometry: bool,
) -> bool {
    let map = &game.map;
    let Some(tile_index) = map.tile_index(x, y) else {
        return false;
    };
    let vehicle = match id {
        Some(CharId::Vehicle(which)) => Some(which),
        _ => None,
    };

    if check_events_and_vehicles {
        if let Some(which) = vehicle {
            let Some(terrain) = terrain(game, x, y) else {
                output::warning(format_args!(
                    "IsPassableTile: Invalid terrain at ({x}, {y})"
                ));
                return false;
            };
            match which {
                VehicleType::Boat if !terrain.boat_pass => return false,
                VehicleType::Ship if !terrain.ship_pass => return false,
                VehicleType::Airship => return terrain.airship_pass,
                _ => {}
            }
        }
        // The last event below the characters with a tile as graphic counts instead of the
        // map. One without a graphic is tile 0: after it the map counts again.
        let mut event_tile_id = 0;
        for (index, event) in map.events.iter().enumerate() {
            let character = &event.data.base;
            if character.is_in_position(x, y)
                && id != Some(CharId::Event(index))
                && character.active
                && event.page.is_some()
                && !character.through
                && character.layer == EventPage::LAYERS_BELOW
                && character.sprite_name.is_empty()
            {
                event_tile_id = character.tile_id();
            }
        }
        if event_tile_id > 0 {
            let passage = passage(&map.passages_up, event_tile_id);
            if passage & passable::ABOVE == 0 {
                return vehicle.is_none() && passage & bit != 0;
            }
        }
    }

    if !check_map_geometry {
        return true;
    }
    let passage = passage(&map.passages_up, upper_tile(map, tile_index));
    if vehicle.is_some() {
        return passage & passable::ABOVE != 0;
    }
    if passage & bit == 0 {
        return false;
    }
    passage & passable::ABOVE == 0 || is_passable_lower_tile(map, bit, tile_index)
}

pub fn bush_depth(game: &Game, x: i32, y: i32) -> i32 {
    if !game.map.is_valid(x, y) {
        return 0;
    }
    let Some(terrain) = terrain(game, x, y) else {
        output::warning(format_args!("GetBushDepth: Invalid terrain at ({x}, {y})"));
        return 0;
    };
    terrain.bush_depth
}

pub fn is_counter(game: &Game, x: i32, y: i32) -> bool {
    let map = &game.map;
    map.tile_index(x, y).is_some_and(|index| {
        passage(&map.passages_up, upper_tile(map, index)) & passable::COUNTER != 0
    })
}

/// The terrain of the database at a place, `None` if its number is not valid.
pub fn terrain(game: &Game, x: i32, y: i32) -> Option<&Terrain> {
    lcf::element(&game.env.db.terrains, terrain_tag(game, x, y))
}

/// `GetTerrainTag`
pub fn terrain_tag(game: &Game, x: i32, y: i32) -> i32 {
    let map = &game.map;
    let Some(chipset) = map::chipset(game).filter(|chipset| !chipset.terrain_data.is_empty())
    else {
        // The editor stores nothing when all terrains are 1
        return 1;
    };
    let mut chip_index = 0;
    // Outside of the map counts the first lower tile
    if let Some(index) = map.tile_index(map.round_x(x), map.round_y(y)) {
        chip_index = chip_id_to_index(map.data.lower_layer[index].into());
        if (BLOCK_E_INDEX..NUM_LOWER_TILES).contains(&chip_index) {
            chip_index =
                substitute(&map.info.lower_tiles, chip_index - BLOCK_E_INDEX) + BLOCK_E_INDEX;
        }
    }
    let tag = chipset.terrain_data.get(chip_index as usize);
    tag.copied().unwrap_or(1).into()
}
