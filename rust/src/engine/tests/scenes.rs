//! Scenes, teleports, vehicles and the ends of a game.

use super::super::scene::SceneKind;
use super::super::vehicle::VehicleType;
use super::*;
use crate::lcf::TreeMap;

/// Every vehicle can go everywhere; each has its music.
fn vehicle_database() -> Database {
    let mut database = database();
    let terrain = &mut database.terrains[0];
    terrain.boat_pass = true;
    terrain.ship_pass = true;
    terrain.airship_pass = true;
    terrain.airship_land = true;
    database.chipsets[0].passable_data_upper = vec![0x1F; 162];
    database.system.boat_name = "b".into();
    database.system.airship_name = "a".into();
    database.system.boat_music.name = "boat".into();
    database.system.airship_music.name = "air".into();
    database
}

/// The party starts at 3, 3.
fn tree_with(change: impl Fn(&mut lcf::Start)) -> TreeMap {
    let mut tree = tree();
    tree.start.party_x = 3;
    tree.start.party_y = 3;
    change(&mut tree.start);
    tree
}

fn with_airship(start: &mut lcf::Start) {
    start.airship_map_id = 1;
    start.airship_x = 3;
    start.airship_y = 3;
}

#[test]
fn boat() {
    let database = vehicle_database();
    let game = compare_with_original(&Case {
        frames: 700,
        tree: tree_with(|start| {
            start.boat_map_id = 1;
            start.boat_x = 6;
            start.boat_y = 3;
        }),
        keys: |frame| match frame {
            1..=60 | 330..=400 => vec![Button::Right],
            70 | 200 | 320 | 420 => vec![Button::Decision],
            90..=150 => vec![Button::Down],
            230..=300 => vec![Button::Left],
            _ => vec![],
        },
        ..Case::new("boat", &database, vec![map_with(vec![])])
    });
    assert_ne!(
        game.vehicle(VehicleType::Boat).data.base.position_y,
        3,
        "it was used"
    );
}

#[test]
fn airship() {
    let database = vehicle_database();
    let map = map_with(vec![event(1, 8, 3, EventPage::TRIGGER_ACTION, vec![])]);
    compare_with_original(&Case {
        frames: 700,
        tree: tree_with(with_airship),
        keys: |frame| match frame {
            10 | 150 | 160 | 260 | 420 => vec![Button::Decision],
            60..=140 => vec![Button::Right],
            270..=330 => vec![Button::Up],
            _ => vec![],
        },
        ..Case::new("airship", &database, vec![map])
    });
}

/// `Set vehicle location` takes the player to another map if he is in the vehicle.
#[test]
fn quick_teleport() {
    let database = vehicle_database();
    let commands = vec![
        command(EventCommand::ENTER_EXIT_VEHICLE, &[]),
        command(EventCommand::SET_VEHICLE_LOCATION, &[2, 0, 2, 7, 8]),
        command(EventCommand::ENTER_EXIT_VEHICLE, &[]),
    ];
    let maps = vec![
        map_with(vec![event(
            1,
            8,
            3,
            EventPage::TRIGGER_AUTO_START,
            commands,
        )]),
        map_with(vec![event(1, 5, 5, EventPage::TRIGGER_ACTION, vec![])]),
    ];
    let game = compare_with_original(&Case {
        frames: 400,
        tree: tree_with(with_airship),
        ..Case::new("quick", &database, maps)
    });
    assert_eq!(game.map_id(), 2);
}

/// A usual teleport of the same frame waits until the quick one is done.
#[test]
fn quick_teleport_with_a_reserved_one() {
    let mut database = vehicle_database();
    let commands = vec![
        command(EventCommand::TELEPORT, &[3, 4, 5]),
        command(EventCommand::SET_VEHICLE_LOCATION, &[-1, 0, 2, 7, 8]),
        command(EventCommand::WAIT, &[50]),
    ];
    database.commonevents = vec![common_event(1, CommonEvent::TRIGGER_PARALLEL, 0, commands)];
    let map = |y| map_with(vec![event(1, 5, y, EventPage::TRIGGER_ACTION, vec![])]);
    compare_with_original(&Case {
        frames: 500,
        tree: tree_with(|_| {}),
        ..Case::new("quick_reserved", &database, vec![map(1), map(2), map(3)])
    });
}

#[test]
fn teleports_and_transitions() {
    let (erase, show) = (EventCommand::ERASE_SCREEN, EventCommand::SHOW_SCREEN);
    let (teleport, wait) = (EventCommand::TELEPORT, EventCommand::WAIT);
    let first = vec![
        command(erase, &[1]),
        command(teleport, &[2, 7, 8]),
        command(wait, &[3]),
        command(show, &[0]),
    ];
    let second = vec![
        command(erase, &[0]),
        command(show, &[1]),
        command(wait, &[20]),
        command(teleport, &[3, 1, 1]),
        command(wait, &[50]),
    ];
    let third = vec![
        command(erase, &[0]),
        command(teleport, &[1, 1, 1]),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    let maps = vec![
        map_with(vec![event(1, 8, 3, EventPage::TRIGGER_AUTO_START, first)]),
        map_with(vec![event(1, 5, 5, EventPage::TRIGGER_PARALLEL, second)]),
        map_with(vec![event(1, 5, 5, EventPage::TRIGGER_AUTO_START, third)]),
    ];
    let database = vehicle_database();
    compare_with_original(&Case {
        frames: 900,
        tree: tree_with(|_| {}),
        ..Case::new("teleports", &database, maps)
    });
}

/// From the foreground, and from a parallel event before the map was visible.
#[test]
fn return_to_title() {
    for trigger in [EventPage::TRIGGER_AUTO_START, EventPage::TRIGGER_PARALLEL] {
        let commands = vec![command(EventCommand::RETURNTO_TITLE_SCREEN, &[])];
        let maps = vec![map_with(vec![event(1, 8, 3, trigger, commands)])];
        compare_with_original(&Case {
            frames: 200,
            ..Case::new("return", &vehicle_database(), maps)
        });
    }
}

#[test]
fn a_wrong_map_ends_the_program() {
    let commands = vec![command(EventCommand::TELEPORT, &[0, 1, 1])];
    let maps = vec![map_with(vec![event(
        1,
        8,
        3,
        EventPage::TRIGGER_AUTO_START,
        commands,
    )])];
    let game = compare_with_original(&Case::new("wrong", &database(), maps));
    assert!(game.report.error.is_some());
}

/// The commands of the title, a new game, and the end of the program.
#[test]
fn title() {
    let commands = vec![command(EventCommand::RETURNTO_TITLE_SCREEN, &[])];
    let maps = vec![map_with(vec![event(
        1,
        8,
        3,
        EventPage::TRIGGER_AUTO_START,
        commands,
    )])];
    let mut database = database();
    let mut play = |ldb_id, frames, keys| {
        database.system.ldb_id = ldb_id;
        compare_with_original(&Case {
            frames,
            title: true,
            keys,
            ..Case::new("title", &database, maps.clone())
        })
    };
    for ldb_id in [2000, 2003] {
        // Load is gray. After the game is over, exit
        let game = play(ldb_id, 900, |frame| match frame {
            110 | 111 | 180 => vec![Button::Down],
            120 | 200 | 300 => vec![Button::Decision],
            190 | 195 => vec![Button::Up],
            _ => vec![],
        });
        assert_ne!(game.scenes.current(), SceneKind::Logo);
        let game = play(ldb_id, 400, |frame| match frame {
            110 => vec![Button::Up],
            130 => vec![Button::Decision],
            _ => vec![],
        });
        assert_eq!(game.scenes.current(), SceneKind::Null);
    }
}

/// The program is left while it shows the first logo, which fades out.
#[test]
fn end_in_the_logo() {
    compare_with_original(&Case {
        pixels: Some(0),
        frames: 30,
        title: true,
        ..Case::new("end-in-logo", &database(), vec![map_with(vec![])])
    });
}

/// Maps that go around at their edges, with events that walk, follow, flee and jump, and
/// events that touch the player. The map is as large as the screen, or larger.
#[test]
fn looping_maps() {
    let database = vehicle_database();
    for (width, height) in [(24, 18), (40, 30)] {
        let triggers = [
            EventPage::TRIGGER_ACTION,
            EventPage::TRIGGER_TOUCHED,
            EventPage::TRIGGER_COLLISION,
            EventPage::TRIGGER_PARALLEL,
        ];
        let movements = [
            EventPage::MOVE_TYPE_RANDOM,
            EventPage::MOVE_TYPE_TOWARD,
            EventPage::MOVE_TYPE_AWAY,
            EventPage::MOVE_TYPE_HORIZONTAL,
            EventPage::MOVE_TYPE_CUSTOM,
        ];
        let mut events = Vec::new();
        for id in 1..=24 {
            let commands = vec![count(id), command(EventCommand::WAIT, &[id % 5])];
            let trigger = triggers[id as usize % triggers.len()];
            let mut event = event(id, id * 7 % width, id * 5 % height, trigger, commands);
            let page = &mut event.pages[0];
            page.move_type = movements[id as usize % movements.len()];
            page.move_frequency = 8;
            page.move_speed = 3 + id % 4;
            page.layer = id % 3;
            page.move_route.repeat = true;
            page.move_route.skippable = true;
            page.move_route.move_commands = [
                MoveCommand::BEGIN_JUMP,
                MoveCommand::MOVE_FORWARD,
                MoveCommand::MOVE_FORWARD,
                MoveCommand::END_JUMP,
                MoveCommand::MOVE_RANDOM,
                MoveCommand::MOVE_AWAY_FROM_HERO,
            ]
            .map(move_command)
            .to_vec();
            events.push(event);
        }
        let mut map = map_of_size(width, height, events);
        map.scroll_type = lcf::Map::SCROLL_TYPE_BOTH;
        let game = compare_with_original(&Case {
            frames: 2500,
            tree: tree_with(|start| {
                start.party_x = 1;
                start.party_y = 1;
                start.boat_map_id = 1;
                start.boat_x = 23;
                start.boat_y = 1;
            }),
            keys: |frame| match frame {
                20 | 300 | 900 | 1400 => vec![Button::Decision],
                1..=200 | 600..=700 => vec![Button::Left],
                310..=500 => vec![Button::Up],
                710..=880 => vec![Button::Right],
                1000..=1300 => vec![Button::Down],
                _ => taps(frame),
            },
            ..Case::new("looping", &database, vec![map])
        });
        let met = (1..=24).filter(|id| game.variables.get(*id) > 0).count();
        assert!(met > 5, "{met} events ran");
    }
}
