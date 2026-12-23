//! Commands for characters on the map.

use super::command::Command;
use super::shared::*;
use super::{get_character, original_event_id};
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::vehicle::VehicleType;
use crate::engine::{character, map, output, player};
use crate::lcf::MoveRoute;

/// `CommandEnterExitVehicle`
pub fn command_enter_exit_vehicle(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    player::get_on_off_vehicle(game);
    true
}

/// `CommandFlashSprite`
pub fn command_flash_sprite(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandProceedWithMovement`
pub fn command_proceed_with_movement(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandHaltAllMovement`
pub fn command_halt_all_movement(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    map::remove_all_pending_moves(game);
    true
}

/// `CommandChangeVehicleGraphic`
pub fn command_change_vehicle_graphic(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandSetVehicleLocation`, code 10850. With the party aboard, or with -1 for a party
/// on foot, it takes the party to another map (`AsyncOp::QuickTeleport`).
pub fn command_set_vehicle_location(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let number = com.param(0).wrapping_add(1);
    let vehicle = VehicleType::from_number(number);
    if vehicle.is_none() {
        // A party without a vehicle has the number of none: the game moves the party
        if number != 0 {
            output::warning(format_args!(
                "SetVehicleLocation: Invalid vehicle ID {number}"
            ));
            return true;
        }
        output::debug(format_args!("SetVehicleLocation: Party referenced"));
    }
    let value = |index| value_or_variable(game, com.param(1), com.param(index));
    let (map_id, x, y) = (value(2), value(3), value(4));
    let same_map = map_id == game.map_id();
    let with_party = game.player.vehicle_type() == vehicle;

    if let Some(which) = vehicle {
        character::move_to(game, CharId::Vehicle(which), map_id, x, y);
    }
    if !with_party {
        return true;
    }
    if same_map {
        player::move_to(game, map_id, x, y);
        if vehicle.is_none() {
            game.player.data.base.jumping = false;
        }
        return true;
    }
    // The party goes to the other map at once, without a transition
    let event_id = original_event_id(game, id);
    if !game.interpreter(id).main_flag && event_id != 0 {
        game.error(format_args!(
            "VehicleTeleport not allowed from parallel map event! Id={event_id}"
        ));
        return false;
    }
    game.interpreter_mut(id).async_op = Some(AsyncOp::QuickTeleport { map_id, x, y });
    true
}

/// `CommandChangeEventLocation`
pub fn command_change_event_location(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandTradeEventLocations`
pub fn command_trade_event_locations(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandPlayerVisibility`
pub fn command_player_visibility(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    todo!("Characters and system")
}

/// `CommandMoveEvent`
pub fn command_move_event(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let event_id = value_or_variable_digit(game, com.param(2), 2, com.param(0));
    let Some(mut character) = get_character(game, id, event_id, "MoveEvent") else {
        return true;
    };
    // The commands for a vehicle in use go to the player
    if let CharId::Vehicle(which) = character
        && game.player.vehicle_type() == Some(which)
    {
        character = CharId::Player;
    }
    let route = MoveRoute {
        repeat: maniac_bitmask(game, com.param(2), 0x1) != 0,
        skippable: com.param(3) != 0,
        move_commands: MoveDecoder::new(com.params(4..usize::MAX), game.env.encoding).collect(),
    };
    let frequency = match com.param(1) {
        frequency @ 1..=8 => frequency,
        _ => 6,
    };
    character::force_move_route(game, character, route, frequency);
    true
}
