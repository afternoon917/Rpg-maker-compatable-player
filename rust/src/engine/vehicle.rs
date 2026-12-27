//! Boat, ship and airship: `src/game_vehicle.cpp`.

use super::env::Env;
use super::game::{CharId, Game};
use super::map::{SCREEN_TILE_SIZE, TILE_SIZE};
use super::system::{self, Bgm};
use super::{character, passability};
use crate::lcf::{EventPage, SaveVehicleLocation};

/// `Game_Vehicle::Type` without "none", which is `None` in an `Option`. The value is the
/// index in `map.vehicles`; saved games and commands count from 1, see [`VehicleType::number`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleType {
    Boat = 0,
    Ship = 1,
    Airship = 2,
}

impl VehicleType {
    pub const ALL: [VehicleType; 3] = [VehicleType::Boat, VehicleType::Ship, VehicleType::Airship];

    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            1 => Some(VehicleType::Boat),
            2 => Some(VehicleType::Ship),
            3 => Some(VehicleType::Airship),
            _ => None,
        }
    }

    pub fn number(self) -> i32 {
        self as i32 + 1
    }
}

pub struct Vehicle {
    pub data: SaveVehicleLocation,
    pub original_move_frequency: i32,
}

impl Vehicle {
    pub fn new(env: &Env, which: VehicleType) -> Self {
        let (system, start) = (&env.db.system, &env.tree.start);
        let (name, index, (map_id, x, y)) = match which {
            VehicleType::Boat => (
                &system.boat_name,
                system.boat_index,
                (start.boat_map_id, start.boat_x, start.boat_y),
            ),
            VehicleType::Ship => (
                &system.ship_name,
                system.ship_index,
                (start.ship_map_id, start.ship_x, start.ship_y),
            ),
            VehicleType::Airship => (
                &system.airship_name,
                system.airship_index,
                (start.airship_map_id, start.airship_x, start.airship_y),
            ),
        };
        let mut data = SaveVehicleLocation {
            vehicle: which.number(),
            ..Default::default()
        };
        let base = &mut data.base;
        base.direction = character::LEFT;
        base.facing = character::LEFT;
        base.set_animation_type(EventPage::ANIM_TYPE_NON_CONTINUOUS);
        base.layer = EventPage::LAYERS_SAME;
        base.set_sprite_graphic(name, index);
        base.map_id = map_id;
        base.position_x = x;
        base.position_y = y;
        base.move_speed = match which {
            VehicleType::Airship => EventPage::MOVE_SPEED_DOUBLE,
            _ => EventPage::MOVE_SPEED_NORMAL,
        };
        Self {
            data,
            original_move_frequency: 2,
        }
    }

    pub fn is_ascending(&self) -> bool {
        self.data.remaining_ascent > 0
    }

    pub fn is_descending(&self) -> bool {
        self.data.remaining_descent > 0
    }

    pub fn is_ascending_or_descending(&self) -> bool {
        self.is_ascending() || self.is_descending()
    }

    /// Height in pixels
    pub fn altitude(&self) -> i32 {
        const UNITS: i32 = SCREEN_TILE_SIZE / TILE_SIZE;
        if !self.data.base.flying {
            0
        } else if self.is_ascending() {
            (SCREEN_TILE_SIZE - self.data.remaining_ascent) / UNITS
        } else if self.is_descending() {
            self.data.remaining_descent / UNITS
        } else {
            SCREEN_TILE_SIZE / UNITS
        }
    }

    pub fn set_default_direction(&mut self) {
        self.data.base.direction = character::LEFT;
        self.data.base.facing = character::LEFT;
    }

    pub fn start_ascent(&mut self) {
        if !self.data.base.flying {
            self.data.remaining_ascent = SCREEN_TILE_SIZE;
            self.data.base.flying = true;
        }
    }

    pub fn start_descent(&mut self) {
        if self.data.base.flying {
            self.data.base.facing = character::LEFT;
            self.data.remaining_descent = SCREEN_TILE_SIZE;
        }
    }

    pub fn force_land(&mut self) {
        self.data.remaining_descent = 0;
        self.data.remaining_ascent = 0;
        self.data.base.flying = false;
    }
}

pub fn update(game: &mut Game, which: VehicleType) {
    character::update(game, CharId::Vehicle(which));
}

pub fn update_next_movement_action(game: &mut Game, which: VehicleType) {
    character::update_forced_move_route(game, CharId::Vehicle(which));
}

pub fn update_animation(game: &mut Game, which: VehicleType) {
    let base = &mut game.vehicle_mut(which).data.base;
    if base.jumping || (which == VehicleType::Airship && !base.flying) {
        base.reset_animation();
        return;
    }
    let limit = if base.stop_count != 0 { 16 } else { 12 };
    base.anim_count = base.anim_count.wrapping_add(1);
    if base.anim_count >= limit {
        base.inc_anim_frame();
    }
}

/// `AnimateAscentDescent`: true while the airship goes up or down.
pub fn animate_ascent_descent(game: &mut Game, which: VehicleType) -> bool {
    let vehicle = game.vehicle_mut(which);
    if vehicle.is_ascending() {
        vehicle.data.remaining_ascent -= 8;
        return true;
    }
    if !vehicle.is_descending() {
        return false;
    }
    vehicle.data.remaining_descent -= 8;
    if !vehicle.is_descending() {
        vehicle.data.base.flying = false;
        let (x, y) = (vehicle.data.base.position_x, vehicle.data.base.position_y);
        if passability::can_land_airship(game, x, y) {
            game.vehicle_mut(which).set_default_direction();
        } else {
            // Up again where it cannot land
            game.vehicle_mut(which).start_ascent();
        }
    }
    true
}

/// Takes over the position of the player, who is aboard.
pub fn sync_with_rider(game: &mut Game, which: VehicleType) {
    let Game { map, player, .. } = game;
    let (base, rider) = (
        &mut map.vehicles[which as usize].data.base,
        &player.data.base,
    );
    base.processed = true;
    base.map_id = rider.map_id;
    base.position_x = rider.position_x;
    base.position_y = rider.position_y;
    base.direction = rider.direction;
    base.facing = rider.facing;
    base.remaining_step = rider.remaining_step;
    update_animation(game, which);
    character::cancel_move_route(game, CharId::Vehicle(which));
}

/// Plays the music of the vehicle (`GetBGM`).
pub fn play_bgm(game: &mut Game, which: VehicleType) {
    let bgm = match which {
        VehicleType::Boat => Bgm::Boat,
        VehicleType::Ship => Bgm::Ship,
        VehicleType::Airship => Bgm::Airship,
    };
    let music = game.system.system_bgm(&game.env, bgm).clone();
    system::bgm_play(game, &music);
}

pub fn set_save_data(game: &mut Game, which: VehicleType, save: SaveVehicleLocation) {
    let data = &mut game.map.vehicles[which as usize].data;
    *data = save;
    // Old saved games of EasyRPG do not have it
    data.vehicle = which.number();
    let name = match which {
        VehicleType::Boat => "Vehicle Boat",
        VehicleType::Ship => "Vehicle Ship",
        VehicleType::Airship => "Vehicle Airship",
    };
    data.base.sanitize(name);
}
