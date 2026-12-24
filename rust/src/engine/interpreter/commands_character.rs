//! Commands for characters on the map.

use super::command::Command;
use super::shared::*;
use super::{get_character, original_event_id};
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::vehicle::VehicleType;
use crate::engine::view::spriteset_map;
use crate::engine::{character, map, output, player};
use crate::lcf::MoveRoute;

/// `CommandEnterExitVehicle`
pub fn command_enter_exit_vehicle(game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    player::get_on_off_vehicle(game);
    true
}

/// `CommandFlashSprite`
pub fn command_flash_sprite(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let value = |shift, index| value_or_variable_bitfield(game, com, 7, shift, index);
    let (event_id, r, g, b, power) = (
        value(0, 0),
        value(1, 1),
        value(2, 2),
        value(3, 3),
        value(4, 4),
    );
    let tenths = com.param(5);
    if let Some(character) = get_character(game, id, event_id, "FlashSprite") {
        // Multiplied by 6, as the original is compiled
        let frames = tenths.wrapping_mul(6);
        game.character_mut(character).flash(r, g, b, power, frames);
        if com.param(6) > 0 {
            game.interpreter_mut(id).setup_wait(tenths);
        }
    }
    true
}

/// `CommandProceedWithMovement`
pub fn command_proceed_with_movement(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    game.interpreter_mut(id).state.wait_movement = true;
    true
}

/// `CommandHaltAllMovement`
pub fn command_halt_all_movement(game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    map::remove_all_pending_moves(game);
    true
}

/// `CommandChangeVehicleGraphic`
pub fn command_change_vehicle_graphic(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let number = com.param(0).wrapping_add(1);
    let Some(which) = VehicleType::from_number(number) else {
        output::warning(format_args!(
            "ChangeVehicleGraphic: Invalid vehicle ID {number}"
        ));
        return true;
    };
    let data = &mut game.vehicle_mut(which).data;
    data.base.set_sprite_graphic(com.string, com.param(1));
    com.string.clone_into(&mut data.orig_sprite_name);
    data.orig_sprite_id = com.param(1);
    true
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
    let Some(character) = get_character(game, id, com.param(0), "ChangeEventLocation") else {
        return true;
    };
    let x = value_or_variable(game, com.param(1), com.param(2));
    let y = value_or_variable(game, com.param(1), com.param(3));
    let map_id = game.character(character).map_id;
    character::move_to(game, character, map_id, x, y);

    // Only for constants, not for variables
    if game.env.is_rpg2k3_commands() && com.param_count() > 4 && com.param(1) == 0 {
        let direction = com.param(4).wrapping_sub(1);
        if direction != -1 {
            let data = game.character_mut(character);
            data.direction = direction;
            data.update_facing();
        }
    }
    true
}

/// `CommandTradeEventLocations`
pub fn command_trade_event_locations(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let first = value_or_variable_bitfield(game, com, 2, 0, 0);
    let second = value_or_variable_bitfield(game, com, 2, 1, 1);
    let first = get_character(game, id, first, "TradeEventLocations EV1");
    let second = get_character(game, id, second, "TradeEventLocations EV2");
    let (Some(first), Some(second)) = (first, second) else {
        return true;
    };
    let location = |character| {
        let data = game.character(character);
        (data.map_id, data.position_x, data.position_y)
    };
    let (from, to) = (location(first), location(second));

    let map_id = game.map_id();
    for (character, (map_id_to, x, y)) in [(first, to), (second, from)] {
        // The party and a vehicle on another map take the party there, and the events of this
        // map are gone. The original goes on with freed memory
        if game.map_id() != map_id && matches!(character, CharId::Event(_)) {
            continue;
        }
        if character == CharId::Player
            && map_id_to != game.map_id()
            && matches!(id, InterpreterId::Event(_))
        {
            // The interpreter of an event cannot outlive its map: the party moves after it
            let op = AsyncOp::QuickTeleport {
                map_id: map_id_to,
                x,
                y,
            };
            game.interpreter_mut(id).async_op = Some(op);
            continue;
        }
        character::move_to(game, character, map_id_to, x, y);
    }
    if game.map_id() != map_id {
        // The original keeps the old tiles and draws events that are freed
        spriteset_map::refresh(game);
    }
    true
}

/// `CommandPlayerVisibility`
pub fn command_player_visibility(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let player = game.character_mut(CharId::Player);
    player.sprite_hidden = com.param(0) == 0;
    player.reset_through();
    true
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
