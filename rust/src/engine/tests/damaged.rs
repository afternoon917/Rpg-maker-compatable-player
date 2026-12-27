//! Game data that no editor writes. The original often ends for it; here nothing may panic,
//! hang or take much memory.

use super::super::actors::{self, Actors};
use super::super::vehicle::VehicleType;
use super::super::{map, passability, pathfinder};
use super::state::party_database;
use super::*;
use crate::lcf;

#[test]
fn huge_map_size() {
    for (width, height) in [(100_000, 100_000), (i32::MAX, i32::MAX), (i32::MAX, 0)] {
        let mut data = map_with(Vec::new());
        (data.width, data.height) = (width, height);
        let game = game_with(database(), data);
        assert!(game.map.tiles_x() <= 500 && game.map.tiles_y() <= 500);
        assert!(game.map.data.lower_layer.len() <= 250_000);
    }
}

/// A new game whose start is map 0 has no map at all
#[test]
fn without_a_map() {
    let mut game = game(Vec::new());
    map::dispose(&mut game);
    assert!(!passability::can_land_airship(&game, 2, 0));
    assert!(!passability::is_passable_tile(
        &game, None, 0xF, 2, 0, true, true
    ));
}

/// An item that is not at the place of its number: who can use it is asked by the number
#[test]
fn equipment_of_a_misnumbered_item() {
    let mut database = database();
    let accessory = |id, usable| lcf::Item {
        id,
        r#type: lcf::Item::TYPE_ACCESSORY,
        actor_set: vec![usable],
        ..Default::default()
    };
    database.items = vec![accessory(2, false), accessory(1, true)];
    let mut actor = lcf::Actor {
        id: 1,
        ..Default::default()
    };
    actor.initial_equipment.accessory_id = 2;
    database.actors = vec![actor];
    let case = Case::new("misnumbered-item", &database, vec![map_with(Vec::new())]);
    let game = compare_with_original(&case);
    assert_eq!(game.actors.get(1).unwrap().data.equipped[4], 0);
}

/// The state has the number that the chipset itself has, not its place
#[test]
fn misnumbered_chipset() {
    let mut database = database();
    database.chipsets[0].id = 7;
    let case = Case::new("misnumbered-chipset", &database, vec![map_with(Vec::new())]);
    compare_with_original(&case);
}

#[test]
fn strange_numbers_of_an_event_page() {
    let database = database();
    let numbers = [i32::MIN, -1, 5000, 100_000, i32::MAX];
    let events = (1..).zip(numbers).map(|(id, number)| {
        let mut event = event(id, id * 3, 5, EventPage::TRIGGER_ACTION, Vec::new());
        let page = &mut event.pages[0];
        page.move_type = EventPage::MOVE_TYPE_RANDOM;
        (page.move_speed, page.move_frequency) = (number, number);
        page.character_direction = number;
        event
    });
    let case = Case {
        frames: 200,
        ..Case::new("page-numbers", &database, vec![map_with(events.collect())])
    };
    compare_with_original(&case);
}

/// The original ends for these; a map without tiles is left
#[test]
fn negative_map_size() {
    let mut data = map_with(Vec::new());
    (data.width, data.height) = (i32::MIN, i32::MIN);
    data.scroll_type = lcf::Map::SCROLL_TYPE_BOTH;
    let mut game = game_with(database(), data);
    update_map_with(&mut game, &[Button::Down]);
    assert_eq!((game.map.tiles_x(), game.map.tiles_y()), (0, 0));
}

#[test]
fn events_at_the_end_of_the_numbers() {
    let database = database();
    let numbers = [i32::MIN, i32::MAX, -1, 100_000_000];
    let events = (1..).zip(numbers).map(|(id, number)| {
        let mut event = event(id, number, number, EventPage::TRIGGER_ACTION, Vec::new());
        event.pages[0].move_type = EventPage::MOVE_TYPE_RANDOM;
        event.pages[0].move_frequency = 8;
        event
    });
    let case = Case {
        frames: 300,
        ..Case::new("far-events", &database, vec![map_with(events.collect())])
    };
    compare_with_original(&case);
}

/// A choice with a number that no byte holds: -1 is not the 255 of "nothing chosen"
#[test]
fn choice_option_without_a_choice() {
    let database = database();
    let option = |number| command(EventCommand::SHOW_CHOICE_OPTION, &[number]);
    let commands = [-1, 256]
        .into_iter()
        .flat_map(|number| [option(number), count_in(1, 1)])
        .chain([command(EventCommand::SHOW_CHOICE_END, &[])]);
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands.collect());
    let case = Case::new("choice-number", &database, vec![map_with(vec![event])]);
    let game = compare_with_original(&case);
    assert_eq!(game.variables.get(1), 0);
}

/// More digits than a number has: the original's limit wraps and gives -1
#[test]
fn number_input_with_too_many_digits() {
    let database = database();
    let input = command(EventCommand::INPUT_NUMBER, &[10001, 1]);
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, vec![input]);
    let case = Case {
        frames: 90,
        keys: |frame| match frame {
            30 | 60 => vec![Button::Decision],
            _ => Vec::new(),
        },
        ..Case::new("many-digits", &database, vec![map_with(vec![event])])
    };
    let game = compare_with_original(&case);
    assert_eq!(game.variables.get(1), -1);
}

#[test]
fn endless_wait() {
    let database = database();
    let events = (1..).zip([50_000_000, i32::MAX]).map(|(id, tenths)| {
        let commands = vec![command(EventCommand::WAIT, &[tenths]), count(id)];
        event(id, id, 5, EventPage::TRIGGER_PARALLEL, commands)
    });
    let case = Case::new("endless-wait", &database, vec![map_with(events.collect())]);
    compare_with_original(&case);
}

/// Limits for variables that exclude each other end the game at once
#[test]
fn variable_limits_that_exclude_each_other() {
    let mut database = database();
    database.system.easyrpg_variable_min_value = i32::MAX;
    let case = Case::new("variable-limits", &database, vec![map_with(Vec::new())]);
    compare_with_original(&case);
}

/// The last level of an actor is a number that no editor writes
#[test]
fn negative_last_level() {
    let mut database = database();
    database.actors = vec![lcf::Actor {
        id: 1,
        final_level: i32::MIN,
        ..Default::default()
    }];
    database.system.party = vec![1];
    let commands = vec![command(EventCommand::CHANGE_LEVEL, &[0, 0, 0, 0, 1, 0])];
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands);
    let mut game = game_with(database, map_with(vec![event]));
    // The actors of the game before this database was set up
    game.actors = Actors::new(&game.env);
    update_map(&mut game);
    assert!(game.actors.get(1).is_some());
}

/// The last level that the database sets
#[test]
fn levels_without_end() {
    for version in [2000, 2003] {
        let mut database = party_database(version);
        database.system.easyrpg_max_level = i32::MAX;
        for actor in &mut database.actors {
            (actor.initial_level, actor.final_level) = (i32::MAX, i32::MAX);
        }
        let mut game = game_with(database, map_with(Vec::new()));
        game.actors = Actors::new(&game.env);
        let actor = game.actors.get(1).unwrap();
        assert_eq!(actor.level(), actor.max_level(&game.env));
        assert!(actor.exp_list.len() < 10_000);
    }
}

/// The original's set of triggers takes a number mod 64: 64 is the decision key
#[test]
fn trigger_beyond_the_known_ones() {
    let database = database();
    let events = vec![event(1, 0, 1, 64, vec![count(1)])];
    let case = Case {
        frames: 60,
        keys: |frame| match frame {
            20 => vec![Button::Decision],
            _ => Vec::new(),
        },
        ..Case::new("trigger-64", &database, vec![map_with(events)])
    };
    let game = compare_with_original(&case);
    assert_eq!(game.variables.get(1), 1);
}

/// A branch far deeper than any editor makes: its result is kept like any other
#[test]
fn very_deep_branch() {
    let database = database();
    let deep = |code, parameters: &[i32]| EventCommand {
        indent: 100_000,
        ..command(code, parameters)
    };
    let commands = vec![
        deep(EventCommand::CONDITIONAL_BRANCH, &[0, 1, 1, 0, 0, 0]),
        count_in(100_001, 1),
        deep(EventCommand::ELSE_BRANCH, &[]),
        count_in(100_001, 2),
        deep(EventCommand::END_BRANCH, &[]),
    ];
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands);
    let case = Case::new("deep-branch", &database, vec![map_with(vec![event])]);
    compare_with_original(&case);
}

/// The speed goes into a shift; `remaining_step` wraps
#[test]
fn move_speed_at_the_end_of_the_numbers() {
    let database = database();
    let events = (1..).zip([i32::MIN, 30, 100_000]).map(|(id, speed)| {
        let mut event = event(id, id * 3, 5, EventPage::TRIGGER_ACTION, Vec::new());
        let page = &mut event.pages[0];
        page.move_type = EventPage::MOVE_TYPE_RANDOM;
        (page.move_speed, page.move_frequency) = (speed, 8);
        event
    });
    let case = Case {
        frames: 200,
        ..Case::new("speed-numbers", &database, vec![map_with(events.collect())])
    };
    compare_with_original(&case);
}

/// The original makes all pictures before the one with this ID. It can do that for the ID in
/// the 2003 test game, but runs out of memory for the other.
#[test]
fn huge_picture_id() {
    for (id, count) in [(3_000_000, 3_000_000), (50_000_000, 0)] {
        let show = command(EventCommand::SHOW_PICTURE, &[id; 14]);
        let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, vec![show]);
        let mut game = game(vec![event]);
        update_map(&mut game);
        assert_eq!(game.pictures.count(), count);
    }
}

/// Tenths of a second whose frames do not fit a number: the original multiplies by 6
#[test]
fn endless_screen_effects() {
    let database = database();
    let tint = command(EventCommand::TINT_SCREEN, &[0, 0, 0, 0, 50_000_000, 0]);
    let flash = command(
        EventCommand::FLASH_SPRITE,
        &[10001, 31, 0, 0, 31, i32::MAX, 0],
    );
    let shake = command(EventCommand::SHAKE_SCREEN, &[2, 9, 50_000_000, 0]);
    let events = (1..)
        .zip([tint, flash, shake])
        .map(|(id, effect)| event(id, id, 5, EventPage::TRIGGER_AUTO_START, vec![effect]));
    let case = Case::new(
        "endless-effects",
        &database,
        vec![map_with(events.collect())],
    );
    compare_with_original(&case);
}

/// Amounts whose negation or sum does not fit a number wrap, as in the original
#[test]
fn amounts_at_the_end_of_the_numbers() {
    let database = database();
    let price = command(EventCommand::SHOW_INN, &[1, i32::MIN, 2]);
    let commands = vec![
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 1, 0, 5]),
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 1, 0, i32::MAX]),
        price,
    ];
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands);
    let case = Case {
        frames: 200,
        keys: |frame| match frame {
            100 => vec![Button::Decision],
            _ => Vec::new(),
        },
        ..Case::new("huge-amounts", &database, vec![map_with(vec![event])])
    };
    compare_with_original(&case);
}

#[test]
fn pan_at_the_end_of_the_numbers() {
    let database = database();
    let pan = |parameters: &[i32]| command(EventCommand::PAN_SCREEN, parameters);
    let commands = vec![
        pan(&[2, 0, 8_388_608, 4, 0]),
        pan(&[2, 1, 3, 31, 0]),
        command(EventCommand::WAIT, &[20]),
        pan(&[3, 0, 0, i32::MAX, 0]),
    ];
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands);
    let case = Case::new("huge-pan", &database, vec![map_with(vec![event])]);
    compare_with_original(&case);
}

/// The distance to an event at the end of the numbers has no positive value
#[test]
fn towards_the_player_from_the_end_of_the_numbers() {
    let database = database();
    let events = (1..)
        .zip([EventPage::MOVE_TYPE_TOWARD, EventPage::MOVE_TYPE_AWAY])
        .map(|(id, move_type)| {
            let mut event = event(id, 3, i32::MIN, EventPage::TRIGGER_ACTION, Vec::new());
            event.pages[0].move_type = move_type;
            event.pages[0].move_frequency = 8;
            event
        });
    let case = Case {
        frames: 200,
        ..Case::new("far-follower", &database, vec![map_with(events.collect())])
    };
    compare_with_original(&case);
}

/// A way to change skills that does not exist is not "no change": the level-up is told
#[test]
fn class_change_with_an_unknown_skill_mode() {
    let mut database = party_database(2003);
    database.system.party = vec![1];
    let change = command(EventCommand::CHANGE_CLASS, &[1, 2, 0, 0, 6, 0, 1]);
    let event = event(
        1,
        5,
        5,
        EventPage::TRIGGER_AUTO_START,
        vec![change, count(1)],
    );
    let case = Case {
        frames: 90,
        ..Case::new("skill-mode", &database, vec![map_with(vec![event])])
    };
    let game = compare_with_original(&case);
    // The event still waits for the message
    assert_eq!(game.variables.get(1), 0);
}

/// With a limit of SP below 0 the command keeps the value from 0 first, then from the limit
#[test]
fn change_sp_with_a_limit_below_zero() {
    let mut database = party_database(2003);
    database.system.easyrpg_max_actor_sp = -5;
    let change = command(EventCommand::CHANGE_SP, &[0, 0, 1, 0, 9000]);
    let event = event(
        1,
        5,
        5,
        EventPage::TRIGGER_AUTO_START,
        vec![change, count(1)],
    );
    let case = Case {
        frames: 5,
        ..Case::new("sp-limit", &database, vec![map_with(vec![event])])
    };
    let game = compare_with_original(&case);
    assert_eq!(game.actors.get(1).unwrap().data.current_sp, -5);
}

/// A teleport on the same map moves the screen by the way of the player
#[test]
fn teleport_to_the_end_of_the_numbers() {
    let database = database();
    let teleport = command(EventCommand::TELEPORT, &[1, -8_388_608, 7]);
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, vec![teleport]);
    let case = Case::new("far-teleport", &database, vec![map_with(vec![event])]);
    compare_with_original(&case);
}

/// Only 16 bits of the direction are used, which makes a positive number out of the last ones
#[test]
fn teleport_with_directions_that_do_not_exist() {
    let database = database();
    let teleports = [-32_768, 32_769, 65_538, 257, i32::MIN].map(|direction| {
        let teleport = command(EventCommand::TELEPORT, &[1, 3, 3, direction]);
        vec![teleport, wait(5)]
    });
    let start = EventPage::TRIGGER_AUTO_START;
    let event = event(1, 5, 5, start, teleports.concat());
    let case = Case {
        options: &["--engine", "rpg2k3e"],
        frames: 600,
        ..Case::new(
            "teleport-directions",
            &database,
            vec![map_with(vec![event])],
        )
    };
    compare_with_original(&case);
}

/// A trigger that does not exist can count as "touched", and then nothing is started
#[test]
fn touched_event_with_a_trigger_beyond_the_known_ones() {
    let database = database();
    let trigger = 64 + EventPage::TRIGGER_TOUCHED;
    let mut touched = event(1, 1, 0, trigger, vec![count(1)]);
    touched.pages[0].layer = EventPage::LAYERS_BELOW;
    let case = Case {
        keys: |frame| {
            if frame > 2 {
                vec![Button::Right]
            } else {
                Vec::new()
            }
        },
        ..Case::new("touched-trigger", &database, vec![map_with(vec![touched])])
    };
    let game = compare_with_original(&case);
    assert_eq!(game.variables.get(1), 0);
}

/// A saved game in which an actor has a class that is not in the database any more
#[test]
fn saved_actor_with_a_missing_class() {
    let mut game = game_with(party_database(2003), map_with(Vec::new()));
    let mut data = Actors::new(&game.env).save_data();
    data[0].class_id = 60;
    data[0].equipped = vec![1, 0, 0, 0, 0];
    actors::set_save_data(&mut game, data);
    let actor = &game.actors.get(1).unwrap().data;
    assert_eq!((actor.class_id, actor.equipped[0]), (0, 0));
}

/// A warning while the actors are made is on the screen once.
#[test]
fn warning_while_the_actors_are_made() {
    let mut database = party_database(2003);
    // Armor that adds a state while it is worn, one that the database does not have
    let armor = database.items.iter_mut().find(|item| item.id == 4);
    let armor = armor.expect("the first actor wears it");
    armor.reverse_state_effect = true;
    armor.state_set = vec![false; 20];
    armor.state_set[19] = true;
    let case = Case {
        // The warnings are on the screen together with the logo
        title: true,
        frames: 30,
        pixels: Some(1),
        ..Case::new("warning-once", &database, vec![map_with(Vec::new())])
    };
    compare_with_original(&case);
}

/// Counters of a saved game at the ends of their range. In the original they go on at the other
/// end.
#[test]
fn counters_at_their_ends() {
    for value in [i32::MIN, i32::MIN + 1, i32::MAX - 1, i32::MAX] {
        let kinds = [
            EventPage::MOVE_TYPE_RANDOM,
            EventPage::MOVE_TYPE_VERTICAL,
            EventPage::MOVE_TYPE_TOWARD,
            EventPage::MOVE_TYPE_CUSTOM,
        ];
        let events = (1..).zip(kinds).map(|(id, move_type)| {
            let mut event = event(id, id, 0, EventPage::TRIGGER_ACTION, Vec::new());
            let page = &mut event.pages[0];
            page.move_type = move_type;
            page.animation_type = EventPage::ANIM_TYPE_SPIN * (id & 1);
            page.move_route.repeat = true;
            page.move_route.move_commands = [
                MoveCommand::INCREASE_TRANSP,
                MoveCommand::DECREASE_TRANSP,
                MoveCommand::MOVE_UP,
            ]
            .map(move_command)
            .to_vec();
            event
        });
        let mut game = game(events.collect());
        let vehicles = [VehicleType::Boat, VehicleType::Ship, VehicleType::Airship];
        for which in vehicles {
            let vehicle = &mut game.vehicle_mut(which).data;
            (vehicle.base.map_id, vehicle.base.flying) = (1, true);
        }
        game.party.data.steps = value;
        let events = (0..game.map.events.len()).map(CharId::Event);
        for id in events.chain(vehicles.map(CharId::Vehicle)) {
            let character = game.character_mut(id);
            character.stop_count = value;
            character.anim_count = value;
            character.max_stop_count = value;
            character.transparency = value;
            character.easyrpg_move_failure_count = value;
        }
        for _ in 0..100 {
            update_map_with(&mut game, &[Button::Down]);
        }
    }
}

/// A command can put a copy of an event anywhere
#[test]
fn way_from_the_end_of_all_numbers() {
    for place in [i32::MIN, i32::MAX] {
        let nobody = event(1, place, place, EventPage::TRIGGER_ACTION, Vec::new());
        let mut game = game(vec![nobody]);
        let search = pathfinder::Search {
            destination: (5, 5),
            steps_max: -1,
            search_max: 1000,
            allow_diagonal: true,
            debug_print: true,
            skip_when_failed: false,
            ignored_events: Vec::new(),
            frequency: 3,
        };
        pathfinder::calculate_move_route(&mut game, CharId::Event(0), &search);
        for _ in 0..50 {
            update_map(&mut game);
        }
    }
}
