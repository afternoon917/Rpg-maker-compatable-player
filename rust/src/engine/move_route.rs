//! The commands of a move route: `UpdateMoveRoute` and `BeginMoveRouteJump` of
//! `src/game_character.cpp`.

use super::character::{self, *};
use super::game::{CharId, Game};
use super::{map, player};
use crate::lcf::{MoveCommand, MoveRoute, Sound};

/// Which route runs. The original holds references to the route and its index; both
/// can be replaced by the events that a step sets off, so they are looked up again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteRef {
    /// `move_route`, set by an event command, with `move_route_index`
    Forced,
    /// The route of this page of the event, with `original_move_route_index`. It stays
    /// this page even when the event changes to another one during the route.
    Page(usize),
}

fn route(game: &Game, id: CharId, which: RouteRef) -> &MoveRoute {
    match (which, id) {
        (RouteRef::Page(page), CharId::Event(index)) => {
            &game.event(index).event.pages[page].data.move_route
        }
        _ => &game.character(id).move_route,
    }
}

fn index_mut(game: &mut Game, id: CharId, which: RouteRef) -> &mut i32 {
    match (which, id) {
        (RouteRef::Page(_), CharId::Event(index)) => {
            &mut game.event_mut(index).data.original_move_route_index
        }
        _ => &mut game.character_mut(id).move_route_index,
    }
}

fn count_move_failure(game: &mut Game, id: CharId) {
    let count = &mut game.character_mut(id).easyrpg_move_failure_count;
    *count = count.wrapping_add(1);
}

/// An update ends at the latest after one round and this many commands. The original goes on
/// for ever if an event in the way gives the character a new route at every attempt.
const MORE_COMMANDS: i32 = 10_000;

pub fn update(game: &mut Game, id: CharId, which: RouteRef) {
    let forced = which == RouteRef::Forced;
    let count = route(game, id, which).move_commands.len() as i32;
    if count == 0 || (forced && !game.character(id).move_route_overwrite) {
        return;
    }
    let start_index = *index_mut(game, id, which);

    for _ in 0..count.saturating_add(MORE_COMMANDS) {
        let character = game.character_mut(id);
        if !character.is_stopping() || character.is_stop_count_active() {
            return;
        }

        // The route is finished
        if *index_mut(game, id, which) >= count {
            if forced {
                game.character_mut(id).move_route_finished = true;
            }
            if !route(game, id, which).repeat {
                if forced {
                    cancel_move_route(game, id);
                }
                return;
            }
            *index_mut(game, id, which) = 0;
            if start_index == 0 {
                return;
            }
        }

        let saved_index = *index_mut(game, id, which);
        let commands = &route(game, id, which).move_commands;
        // Missing only if an event has put a shorter route in its place
        let Some(command) = usize::try_from(saved_index)
            .ok()
            .and_then(|index| commands.get(index))
        else {
            return;
        };
        let code = command.command_id;
        let parameter_a = command.parameter_a;
        let (old_direction, old_facing) = {
            let character = game.character(id);
            (character.direction, character.facing)
        };
        let restore = |game: &mut Game| {
            let character = game.character_mut(id);
            character.direction = old_direction;
            character.facing = old_facing;
        };

        match code {
            MoveCommand::MOVE_UP..=MoveCommand::MOVE_FORWARD => {
                turn_for_move(game, id, code);
                let direction = game.character(id).direction;
                move_(game, id, direction);

                if game.character(id).is_stopping() {
                    if !route(game, id, which).skippable {
                        count_move_failure(game, id);
                        return;
                    }
                    restore(game);
                }
                let character = game.character_mut(id);
                if code == MoveCommand::MOVE_FORWARD {
                    character.facing = old_facing;
                }
                character.set_max_stop_count_for_step();
            }
            MoveCommand::FACE_UP..=MoveCommand::FACE_AWAY_FROM_HERO => {
                game.character_mut(id).direction = old_facing;
                turn(game, id, code);
                let character = game.character_mut(id);
                character.facing = character.direction;
                character.set_max_stop_count_for_turn();
                character.stop_count = 0;
            }
            MoveCommand::WAIT => {
                let character = game.character_mut(id);
                character.set_max_stop_count_for_wait();
                character.stop_count = 0;
            }
            MoveCommand::BEGIN_JUMP => {
                if !begin_jump(game, id, which) {
                    if !route(game, id, which).skippable {
                        *index_mut(game, id, which) = saved_index;
                        count_move_failure(game, id);
                        return;
                    }
                    restore(game);
                }
            }
            MoveCommand::SWITCH_ON | MoveCommand::SWITCH_OFF => {
                game.switches
                    .set(parameter_a, code == MoveCommand::SWITCH_ON);
                // If the refresh changes the page of this event, the index becomes 0
                // and the route stops. Going one on first makes that visible at 0.
                *index_mut(game, id, which) += 1;
                game.map.set_need_refresh(true);
                map::refresh(game);
                let index = index_mut(game, id, which);
                if *index == 0 {
                    return;
                }
                *index -= 1;
            }
            MoveCommand::CHANGE_GRAPHIC => {
                let name = command.parameter_string.clone();
                move_route_set_sprite_graphic(game, id, &name, parameter_a);
            }
            MoveCommand::PLAY_SOUND_EFFECT => {
                if !matches!(command.parameter_string.as_str(), "(OFF)" | "(Brak)") {
                    let sound = Sound {
                        name: command.parameter_string.clone(),
                        volume: parameter_a,
                        tempo: command.parameter_b,
                        balance: command.parameter_c,
                    };
                    super::system::se_play(game, &sound, false);
                }
            }
            _ => simple_command(game, id, code),
        }

        game.character_mut(id).easyrpg_move_failure_count = 0;
        let index = index_mut(game, id, which);
        *index += 1;
        if *index == start_index {
            return;
        }
    }
}

/// Commands that change one field.
fn simple_command(game: &mut Game, id: CharId, code: i32) {
    let character = game.character_mut(id);
    match code {
        MoveCommand::LOCK_FACING => character.set_facing_locked(true),
        MoveCommand::UNLOCK_FACING => character.set_facing_locked(false),
        MoveCommand::INCREASE_MOVEMENT_SPEED => {
            character.move_speed = character.move_speed.wrapping_add(1).min(6);
        }
        MoveCommand::DECREASE_MOVEMENT_SPEED => {
            character.move_speed = character.move_speed.wrapping_sub(1).max(1);
        }
        MoveCommand::INCREASE_MOVEMENT_FREQUENCE => {
            character.move_frequency = character.move_frequency.wrapping_add(1).min(8);
        }
        MoveCommand::DECREASE_MOVEMENT_FREQUENCE => {
            character.move_frequency = character.move_frequency.wrapping_sub(1).max(1);
        }
        MoveCommand::WALK_EVERYWHERE_ON | MoveCommand::WALK_EVERYWHERE_OFF => {
            let through = code == MoveCommand::WALK_EVERYWHERE_ON;
            character.through = through;
            character.move_route_through = through;
        }
        MoveCommand::STOP_ANIMATION => character.anim_paused = 1,
        MoveCommand::START_ANIMATION => character.anim_paused = 0,
        MoveCommand::INCREASE_TRANSP => {
            character.set_transparency(character.transparency.wrapping_add(1))
        }
        MoveCommand::DECREASE_TRANSP => {
            character.set_transparency(character.transparency.wrapping_sub(1))
        }
        _ => {}
    }
}

/// The direction for one of the commands that move.
fn turn_for_move(game: &mut Game, id: CharId, code: i32) {
    match code {
        MoveCommand::MOVE_UP..=MoveCommand::MOVE_UPLEFT => {
            game.character_mut(id).direction = code;
        }
        MoveCommand::MOVE_RANDOM => turn_random(game, id),
        MoveCommand::MOVE_TOWARDS_HERO => turn_toward_character(game, id, CharId::Player),
        MoveCommand::MOVE_AWAY_FROM_HERO => turn_away_from_character(game, id, CharId::Player),
        _ => {}
    }
}

/// The direction for one of the commands that turn.
fn turn(game: &mut Game, id: CharId, code: i32) {
    match code {
        MoveCommand::FACE_UP => game.character_mut(id).direction = UP,
        MoveCommand::FACE_RIGHT => game.character_mut(id).direction = RIGHT,
        MoveCommand::FACE_DOWN => game.character_mut(id).direction = DOWN,
        MoveCommand::FACE_LEFT => game.character_mut(id).direction = LEFT,
        MoveCommand::TURN_90_DEGREE_RIGHT => game.character_mut(id).turn_90_degree_right(),
        MoveCommand::TURN_90_DEGREE_LEFT => game.character_mut(id).turn_90_degree_left(),
        MoveCommand::TURN_180_DEGREE => game.character_mut(id).turn_180_degree(),
        MoveCommand::TURN_90_DEGREE_RANDOM => turn_90_degree_left_or_right(game, id),
        MoveCommand::FACE_RANDOM_DIRECTION => turn_random(game, id),
        MoveCommand::FACE_HERO => turn_toward_character(game, id, CharId::Player),
        MoveCommand::FACE_AWAY_FROM_HERO => turn_away_from_character(game, id, CharId::Player),
        _ => {}
    }
}

/// `BeginMoveRouteJump`: adds up the moves until the end of the jump. False if the way
/// is blocked; without an end of the jump the rest of the route is skipped.
fn begin_jump(game: &mut Game, id: CharId, which: RouteRef) -> bool {
    let (mut dx, mut dy) = (0, 0);
    loop {
        *index_mut(game, id, which) += 1;
        let index = *index_mut(game, id, which);
        let commands = &route(game, id, which).move_commands;
        let Some(code) = commands
            .get(index as usize)
            .map(|command| command.command_id)
        else {
            // The caller goes one on
            *index_mut(game, id, which) -= 1;
            return true;
        };
        match code {
            MoveCommand::MOVE_UP..=MoveCommand::MOVE_FORWARD => {
                turn_for_move(game, id, code);
                let direction = game.character(id).direction;
                dx += dx_from_direction(direction);
                dy += dy_from_direction(direction);
            }
            MoveCommand::FACE_UP..=MoveCommand::FACE_AWAY_FROM_HERO => turn(game, id, code),
            MoveCommand::END_JUMP => {
                let character = game.character(id);
                let x = character.position_x.wrapping_add(dx);
                let y = character.position_y.wrapping_add(dy);
                let success = character::jump(game, id, x, y);
                if success {
                    game.character_mut(id).set_max_stop_count_for_step();
                }
                return success;
            }
            _ => {}
        }
    }
}

/// `virtual MoveRouteSetSpriteGraphic`
fn move_route_set_sprite_graphic(game: &mut Game, id: CharId, name: &str, index: i32) {
    match id {
        CharId::Player => player::move_route_set_sprite_graphic(game, name, index),
        _ => game.character_mut(id).set_sprite_graphic(name, index),
    }
}
