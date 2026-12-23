//! Game data that no editor writes. The original often ends for it; here nothing may panic,
//! hang or take much memory.

use super::super::actors::Actors;
use super::super::{map, passability};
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
