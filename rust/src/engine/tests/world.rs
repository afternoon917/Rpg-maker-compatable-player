//! Maps and what moves on them: passability, routes, vehicles and scrolling.

use std::rc::Rc;

use super::super::map;
use super::*;

use crate::gfx::image::files;
use EventCommand as C;
use EventPage as P;
use lcf::MapInfo;

/// An event that is a tile of the upper layer, or without a graphic for tile 0
fn tile_event(id: i32, x: i32, y: i32, tile: i32) -> Event {
    let mut event = event(id, x, y, P::TRIGGER_ACTION, vec![]);
    event.pages[0].layer = P::LAYERS_BELOW;
    event.pages[0].character_index = tile;
    event
}

/// Events below the characters that are tiles take the place of the map. An event without a
/// graphic there makes the map count again, if it is a later one.
#[test]
fn tile_events_on_one_place() {
    let mut database = database();
    let chipset = &mut database.chipsets[0];
    chipset.passable_data_upper[5] = 0;
    chipset.passable_data_upper[6] = 0x1F;
    let mut events = Vec::new();
    let places: [&[i32]; 6] = [&[5], &[5, 0], &[0, 5], &[5, 6], &[6, 5], &[6, 5, 0]];
    for (y, tiles) in (0..).zip(places) {
        for tile in tiles {
            events.push(tile_event(events.len() as i32 + 1, 3, y * 2, *tile));
        }
        let mut walker = event(events.len() as i32 + 1, 2, y * 2, P::TRIGGER_ACTION, vec![]);
        walker.pages[0].move_type = P::MOVE_TYPE_HORIZONTAL;
        walker.pages[0].move_frequency = 8;
        events.push(walker);
    }
    for ldb_id in [2000, 2003] {
        database.system.ldb_id = ldb_id;
        compare_with_original(&Case {
            frames: 60,
            ..Case::new("tile_events", &database, vec![map_with(events.clone())])
        });
    }
}

/// The original does not end here: no comparison.
#[test]
fn music_of_parents_in_a_circle() {
    let mut game = game(vec![]);
    let tree = Rc::make_mut(&mut game.env.tree);
    for (id, parent) in [(1, 2), (2, 3), (3, 1)] {
        let info = &mut tree.maps[id];
        info.parent_map = parent;
        info.music_type = MapInfo::MUSIC_TYPE_PARENT;
        info.music.name = "music".into();
    }
    map::play_bgm(&mut game);
}

/// Event 1 goes up until event 2 is in its way. That one gives it the route again at every
/// attempt, so the round never comes back to its first command. The original does not end
/// here: no comparison.
#[test]
fn route_that_begins_again_at_every_attempt() {
    let up = MoveCommand::MOVE_UP;
    let ready = [MoveCommand::SWITCH_ON, 5];
    let route = [&[1, 8, 1, 1, up, up][..], &ready, &[up]].concat();
    let in_branch = |indent, code, parameters: &[i32]| text_command(code, indent, "", parameters);
    let give_route = |switch, value| {
        [
            command(C::CONDITIONAL_BRANCH, &[0, switch, value, 0, 0, 0]),
            in_branch(1, C::CONTROL_SWITCHES, &[0, 4, 4, 0]),
            in_branch(1, C::MOVE_EVENT, &route),
            in_branch(0, C::END_BRANCH, &[]),
        ]
    };
    // At the beginning, and when event 1 stands before this one
    let commands = [give_route(4, 1), give_route(5, 0)].concat();
    let mut game = game(vec![
        event(1, 5, 8, P::TRIGGER_ACTION, vec![]),
        event(2, 5, 5, P::TRIGGER_PARALLEL, commands),
    ]);
    for _ in 0..60 {
        update_map(&mut game);
    }
    assert!(game.switches.get(5));
    assert_eq!(game.event(0).data.base.position_y, 6);
}

/// Two panoramas in every frame, also in the last one of the program.
#[test]
fn panorama_changes_until_the_end() {
    let panorama = |name, parameters: &[i32]| text_command(C::CHANGE_PBG, 0, name, parameters);
    let commands = vec![
        panorama("small", &[0, 0, 0, 0, 0, 0]),
        panorama("large", &[1, 0, 1, 5, 0, 0]),
    ];
    let events = vec![event(1, 5, 5, P::TRIGGER_PARALLEL, commands)];
    let mut database = database();
    database.system.ldb_id = 2003;
    compare_with_original(&Case {
        frames: 10,
        files: vec![
            ("Panorama/small.png", files::png(80, 100)),
            ("Panorama/large.png", files::png(640, 480)),
        ],
        ..Case::new("panorama_until_the_end", &database, vec![map_with(events)])
    });
}

/// Events with speeds, frequencies, directions and pictures that no editor writes, one that
/// commands put far away from the map, and where they are on the screen
#[test]
fn numbers_out_of_range() {
    let numbers = [-9, -1, 0, 5, 7, 8, 9, 77, i32::MAX, i32::MIN];
    let mut events = Vec::new();
    for (x, number) in (0..).zip(numbers) {
        for kind in 0..5 {
            let mut event = event(events.len() as i32 + 1, 2 * x, 3 * kind, 0, vec![]);
            let page = &mut event.pages[0];
            page.move_type = P::MOVE_TYPE_HORIZONTAL;
            page.move_frequency = 8;
            let field = [
                &mut page.move_speed,
                &mut page.move_frequency,
                &mut page.character_direction,
                &mut page.character_pattern,
                &mut page.animation_type,
            ]
            .into_iter()
            .nth(kind as usize);
            *field.unwrap() = number;
            if x % 2 == 1 {
                page.move_type = P::MOVE_TYPE_CUSTOM;
                page.move_route.repeat = true;
                page.move_route.move_commands = [
                    MoveCommand::MOVE_FORWARD,
                    MoveCommand::TURN_90_DEGREE_LEFT,
                    MoveCommand::WAIT,
                    MoveCommand::INCREASE_MOVEMENT_SPEED,
                    MoveCommand::DECREASE_MOVEMENT_FREQUENCE,
                ]
                .map(move_command)
                .into();
            }
            events.push(event);
        }
    }
    let commands = vec![
        command(C::CONTROL_VARS, &[0, 1, 1, 0, 0, 9_999_999, 0]),
        command(C::CHANGE_EVENT_LOCATION, &[1, 1, 1, 1]),
        command(C::CONTROL_VARS, &[0, 2, 2, 0, 6, 1, 4]),
        command(C::CONTROL_VARS, &[0, 3, 3, 0, 6, 1, 5]),
        command(C::WAIT, &[1]),
    ];
    events.push(event(51, 19, 14, P::TRIGGER_PARALLEL, commands));
    let mut database = database();
    for ldb_id in [2000, 2003] {
        database.system.ldb_id = ldb_id;
        compare_with_original(&Case {
            frames: 80,
            ..Case::new("out_of_range", &database, vec![map_with(events.clone())])
        });
    }
}
