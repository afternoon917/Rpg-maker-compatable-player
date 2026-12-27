//! The way of a character to a tile around everything that is between: `CalculateMoveRoute` of
//! `src/game_character.cpp`.

use std::collections::HashSet;

use super::character;
use super::game::{CharId, Game};
use super::{output, passability};
use crate::lcf::{MoveCommand, MoveRoute};

/// `CalculateMoveRouteArgs`
#[derive(Clone, Debug)]
pub struct Search {
    pub destination: (i32, i32),
    /// Number of steps of the route, -1 for all
    pub steps_max: i32,
    /// Number of tiles that are looked at
    pub search_max: i32,
    pub allow_diagonal: bool,
    pub debug_print: bool,
    /// The character leaves out steps that are blocked when it goes.
    pub skip_when_failed: bool,
    /// IDs of events that are no obstacle
    pub ignored_events: Vec<i32>,
    pub frequency: i32,
}

/// `SearchNode`: a tile that can be reached
#[derive(Clone, Copy)]
struct Node {
    x: i32,
    y: i32,
    /// How the character gets there from `parent`, one of the first `MoveCommand`s
    direction: i32,
    /// Index of the tile before it, `None` for the start
    parent: Option<usize>,
    /// Only for the texts of the debug mode
    id: i32,
}

const PREFIX: &str = "Game_Interpreter::CommandSearchPath: ";

/// Offset and direction of the neighbors, in the order in which they are looked at. The last
/// four are the diagonal ones.
const NEIGHBORS: [(i32, i32, i32); 8] = [
    (1, 0, MoveCommand::MOVE_RIGHT),
    (0, -1, MoveCommand::MOVE_UP),
    (-1, 0, MoveCommand::MOVE_LEFT),
    (0, 1, MoveCommand::MOVE_DOWN),
    (-1, 1, MoveCommand::MOVE_DOWNLEFT),
    (1, -1, MoveCommand::MOVE_UPRIGHT),
    (-1, -1, MoveCommand::MOVE_UPLEFT),
    (1, 1, MoveCommand::MOVE_DOWNRIGHT),
];

/// `CalculateMoveRoute`: gives the character a route to its destination, or to the nearest tile
/// that it can reach.
pub fn calculate_move_route(game: &mut Game, id: CharId, search: &Search) {
    character::cancel_move_route(game, id);

    let base = game.character(id);
    let start = (base.position_x, base.position_y);
    if start == search.destination || search.steps_max == 0 {
        return;
    }
    let (dest_x, dest_y) = search.destination;
    let ignored_count = search.ignored_events.len();
    if search.debug_print {
        output::debug(format_args!(
            "{PREFIX}start search, character x{} y{}, to x{dest_x}, y{dest_y}, \
            ignored event ids count: {ignored_count}",
            start.0, start.1
        ));
    }
    let (nodes, Some(closest)) = find(game, id, start, search) else {
        return;
    };

    if search.debug_print {
        let node = nodes[closest];
        output::debug(format_args!(
            "{PREFIX}trying to return route from x:{} y:{} to x:{} y:{} (id:{})",
            start.0, start.1, node.x, node.y, node.id
        ));
    }
    let Some(directions) = directions_to(&nodes, closest, search) else {
        print_route(&[], start, search);
        return;
    };
    let command = |command_id| MoveCommand {
        command_id,
        ..Default::default()
    };
    let steps = directions.iter().copied();
    let route = MoveRoute {
        move_commands: (steps.chain([MoveCommand::WAIT]).map(command)).collect(),
        repeat: false,
        skippable: search.skip_when_failed,
    };
    character::force_move_route(game, id, route, search.frequency);
    print_route(&directions, start, search);
}

/// The text of the original has a comma too much, so its values are at the wrong places.
fn print_route(directions: &[i32], start: (i32, i32), search: &Search) {
    if search.debug_print {
        let route: Vec<String> = directions.iter().map(i32::to_string).collect();
        output::debug(format_args!(
            "{PREFIX}setting route  (ignored event ids count: {{}}) for character x{} y{}",
            route.join(","),
            start.0
        ));
    }
}

/// All tiles that were found, and which of them is the destination or the nearest one to it
fn find(
    game: &mut Game,
    id: CharId,
    start: (i32, i32),
    search: &Search,
) -> (Vec<Node>, Option<usize>) {
    let (dest_x, dest_y) = search.destination;
    // The tiles are looked at in the order in which they were found
    let mut nodes = vec![Node {
        x: start.0,
        y: start.1,
        direction: -1,
        parent: None,
        id: 0,
    }];
    let mut seen = HashSet::from([start]);
    let mut last_id: i32 = 0;
    let mut closest = None;
    let mut closest_distance = i32::MAX;
    let neighbors = match search.allow_diagonal {
        true => &NEIGHBORS[..],
        false => &NEIGHBORS[..4],
    };

    let limit = usize::try_from(search.search_max).unwrap_or(0);
    let mut index = 0;
    while index < nodes.len() && index < limit {
        let node = nodes[index];
        if (node.x, node.y) == search.destination {
            return (nodes, Some(index));
        }
        for (dx, dy, direction) in neighbors {
            last_id = last_id.wrapping_add(1);
            let x = wrap(
                node.x.wrapping_add(*dx),
                game.map.tiles_x(),
                game.map.loop_horizontal(),
            );
            let y = wrap(
                node.y.wrapping_add(*dy),
                game.map.tiles_y(),
                game.map.loop_vertical(),
            );
            if seen.contains(&(x, y)) || !can_go(game, id, node, (*dx, *dy), (x, y), search) {
                continue;
            }
            seen.insert((x, y));
            nodes.push(Node {
                x,
                y,
                direction: *direction,
                parent: Some(index),
                id: last_id,
            });
            if search.debug_print {
                output::debug(format_args!(
                    "{PREFIX}discovered id:{last_id} x:{x} y:{y} parentX:{} parentY:{}\
                    parentID:{} direction: {direction}",
                    node.x, node.y, node.id
                ));
            }
        }

        let distance = |from: i32, to: i32| from.wrapping_sub(to).wrapping_abs();
        let distance = distance(dest_x, node.x).wrapping_add(distance(dest_y, node.y));
        if distance < closest_distance {
            closest = Some(index);
            closest_distance = distance;
            if search.debug_print {
                output::debug(format_args!(
                    "{PREFIX}new closest node at x:{} y:{} id:{}",
                    node.x, node.y, node.id
                ));
            }
        }
        index += 1;
    }
    (nodes, closest)
}

fn wrap(place: i32, size: i32, is_loop: bool) -> i32 {
    match is_loop {
        true if place >= size => place - size,
        true if place < 0 => place + size,
        _ => place,
    }
}

/// Whether the character can go from the tile to its neighbor `to`. The directions there come
/// from `to` when the map has already begun anew, as in the original.
fn can_go(
    game: &mut Game,
    id: CharId,
    node: Node,
    (dx, dy): (i32, i32),
    to: (i32, i32),
    search: &Search,
) -> bool {
    let from = (node.x, node.y);
    let mut check = |to: (i32, i32), with_events: bool| {
        let ignored = match with_events {
            true => search.ignored_events.as_slice(),
            false => &[],
        };
        passability::check_way(game, id, from, to, with_events, ignored)
    };
    // Something can stand on the destination
    let is_free = check(to, true) || (to == search.destination && check(to, false));
    // One of both ways around a corner has to be free
    let is_straight = dx == 0 || dy == 0;
    is_free
        && (is_straight
            || check((from.0.wrapping_add(dx), from.1), true)
            || check((from.0, from.1.wrapping_add(dy)), true))
}

/// The steps to a tile, `None` if there shall be none.
///
/// Sic: when there are more than `steps_max`, the first ones are missing and not the last ones.
/// And the start counts as a step.
fn directions_to(nodes: &[Node], closest: usize, search: &Search) -> Option<Vec<i32>> {
    let steps_max = match search.steps_max {
        -1 => usize::MAX,
        steps => usize::try_from(steps).ok()?,
    };
    let mut directions = Vec::new();
    let mut next = Some(closest);
    for _ in 0..steps_max {
        let Some(node) = next.map(|index| nodes[index]) else {
            break;
        };
        if node.direction >= 0 {
            directions.push(node.direction);
        }
        next = node.parent;
        if search.debug_print
            && let Some(parent) = next.map(|index| nodes[index])
        {
            output::debug(format_args!(
                "{PREFIX}found parent leading to x:{} y:{}, it's at x:{} y:{} dir:{}",
                node.x, node.y, parent.x, parent.y, parent.direction
            ));
        }
    }
    directions.reverse();
    Some(directions)
}
