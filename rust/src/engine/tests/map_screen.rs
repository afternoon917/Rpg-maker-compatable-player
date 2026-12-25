//! The map and what the screen shows over it: effects, weather, battle animations, panoramas,
//! tiles and encounters.

use super::super::map_data::BLOCK_E;
use super::*;
use crate::gfx::image::files;
use crate::lcf::{
    Animation, AnimationFrame, AnimationTiming, Encounter, MapInfo, Sound, Terrain, TreeMap,
};

const ENGINES: [i32; 2] = [2000, 2003];

/// An event that runs once in the foreground
fn script(mut commands: Vec<EventCommand>) -> Event {
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    event(1, 8, 3, EventPage::TRIGGER_AUTO_START, commands)
}

/// The party starts in the middle of a map of 40x30.
fn in_the_middle() -> TreeMap {
    let mut tree = tree();
    tree.start.party_x = 20;
    tree.start.party_y = 15;
    tree
}

/// Walks around the map, 100 frames in each direction.
fn walk(frame: i32) -> Vec<Button> {
    let directions = [
        Button::Right,
        Button::Down,
        Button::Left,
        Button::Left,
        Button::Up,
        Button::Right,
    ];
    vec![directions[(frame / 100) as usize % 6]]
}

/// Tones, flashes and shakes, with and without waiting, that interrupt each other. The last
/// parameters are only for RPG Maker 2003.
#[test]
fn tint_flash_and_shake() {
    let (tint, flash, shake) = (
        EventCommand::TINT_SCREEN,
        EventCommand::FLASH_SCREEN,
        EventCommand::SHAKE_SCREEN,
    );
    let commands = vec![
        command(tint, &[50, 150, 0, 200, 5, 1]),
        count(1),
        command(tint, &[0, 33, 77, 10, 20, 0]),
        command(flash, &[31, 20, 10, 25, 7, 0]),
        command(shake, &[4, 5, 9, 1]),
        count(1),
        // Without time: at once
        command(tint, &[100, 100, 100, 100, 0, 1]),
        command(flash, &[1, 2, 3, 31, 0, 1]),
        command(flash, &[1, 2, 3, 31, 4, 1]),
        count(1),
        // Shakes go over into each other
        command(shake, &[9, 9, 10, 0]),
        wait(4),
        command(shake, &[1, 1, 10, 0]),
        wait(3),
        command(shake, &[0, 0, 0, 0]),
        wait(1),
        // Without an end, and their end
        command(shake, &[9, 9, 0, 0, 1]),
        command(flash, &[31, 31, 31, 31, 3, 1, 1]),
        wait(20),
        command(shake, &[3, 2, 5, 1, 1]),
        command(tint, &[200, 0, 200, 0, 3, 0]),
        wait(5),
        command(shake, &[0, 0, 0, 1, 2]),
        command(flash, &[0, 0, 0, 0, 0, 1, 2]),
        wait(3),
        // Unknown kinds
        command(shake, &[5, 5, 5, 1, 3]),
        command(flash, &[5, 5, 5, 5, 5, 1, 3]),
        // A usual shake after an endless one
        command(shake, &[9, 9, 5, 1, 1]),
        command(shake, &[2, 9, 12, 1, 0]),
        count(1),
        command(flash, &[9, 9, 9, 9, 6, 1, 0]),
        // Every strength and speed
        command(shake, &[1, 9, 5, 1, 0]),
        command(shake, &[2, 8, 5, 1, 0]),
        command(shake, &[3, 7, 5, 1, 0]),
        command(shake, &[5, 6, 5, 1, 0]),
        command(shake, &[6, 4, 5, 1, 0]),
        command(shake, &[7, 3, 5, 1, 0]),
        command(shake, &[8, 1, 5, 1, 0]),
        // The next map takes the flash away
        command(flash, &[31, 31, 31, 31, 90, 0, 0]),
        command(tint, &[0, 0, 0, 0, 90, 0]),
        command(shake, &[9, 9, 90, 0, 0]),
        command(EventCommand::TELEPORT, &[2, 3, 3]),
        wait(20),
    ];
    let patch: &[&str] = &["--patch-rpg2k3-commands"];
    for (ldb_id, options) in [(2000, &[][..]), (2003, &[]), (2000, patch)] {
        let database = database_of(ldb_id);
        let maps = vec![map_with(vec![script(commands.clone())]), map_with(vec![])];
        let game = compare_with_original(&Case {
            frames: 1000,
            options,
            ..Case::new("effects", &database, maps)
        });
        assert_eq!((game.map_id(), game.variables.get(1)), (2, 4));
    }
}

/// Damage of the ground flashes the screen.
#[test]
fn flash_of_the_ground() {
    let mut database = database_of(2003);
    database.terrains[0].damage = 3;
    let mut actor = lcf::Actor {
        id: 1,
        ..Default::default()
    };
    actor.setup(lcf::Engine::Rm2k3);
    database.actors = vec![actor];
    let mut tree = in_the_middle();
    tree.start.party_x = 2;
    compare_with_original(&Case {
        frames: 300,
        tree,
        keys: walk,
        ..Case::new("ground", &database, vec![map_of_size(40, 30, vec![])])
    });
}

/// All kinds of weather take random numbers in each frame, fog and sand also for a picture
/// when the map is drawn. The map scrolls meanwhile.
#[test]
fn weather() {
    let weather = EventCommand::WEATHER_EFFECTS;
    let mut commands = Vec::new();
    for (kind, strength, time) in [
        (1, 0, 5),
        (2, 1, 9),
        (0, 0, 2),
        (3, 2, 8),
        (4, 0, 40),
        (4, 0, 5),
        (4, 2, 5),
        (1, 7, 5),
        (5, 1, 5),
        (-1, -3, 5),
        (2, 2, 40),
        (3, 1, 5),
    ] {
        commands.push(command(weather, &[kind, strength]));
        commands.push(wait(time));
    }
    let mut parallel = event(1, 8, 3, EventPage::TRIGGER_PARALLEL, commands);
    parallel.pages[0]
        .event_commands
        .push(command(EventCommand::ERASE_EVENT, &[]));
    for ldb_id in ENGINES {
        let database = database_of(ldb_id);
        compare_with_original(&Case {
            frames: 1000,
            tree: in_the_middle(),
            keys: walk,
            ..Case::new(
                "weather",
                &database,
                vec![map_of_size(40, 30, vec![parallel.clone()])],
            )
        });
    }
}

/// When fog and sand are drawn for the first time depends on what the screen shows: an erased
/// screen, a teleport, a message, and the next game after the title.
#[test]
fn weather_and_transitions() {
    let weather = EventCommand::WEATHER_EFFECTS;
    let (erase, show) = (EventCommand::ERASE_SCREEN, EventCommand::SHOW_SCREEN);
    let first = vec![
        command(erase, &[0]),
        command(weather, &[3, 1]),
        wait(7),
        command(show, &[1]),
        wait(3),
        command(EventCommand::TELEPORT, &[2, 7, 8]),
        wait(3),
    ];
    let second = vec![
        command(weather, &[4, 1]),
        command(erase, &[1]),
        command(EventCommand::TELEPORT, &[3, 7, 8]),
        wait(5),
        command(show, &[1]),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    let third = vec![
        wait(9),
        command(weather, &[1, 1]),
        wait(9),
        command(EventCommand::RETURNTO_TITLE_SCREEN, &[]),
    ];
    for ldb_id in ENGINES {
        let database = database_of(ldb_id);
        let maps = [&first, &second, &third]
            .map(|commands| map_with(vec![script(commands.clone())]))
            .to_vec();
        compare_with_original(&Case {
            frames: 700,
            title: true,
            keys: |frame| match frame {
                110 | 150 => vec![Button::Decision],
                _ => vec![],
            },
            ..Case::new("weather_scenes", &database, maps)
        });
    }
}

fn timing(frame: i32, scope: i32, color: [i32; 3], power: i32) -> AnimationTiming {
    AnimationTiming {
        frame,
        flash_scope: scope,
        flash_red: color[0],
        flash_green: color[1],
        flash_blue: color[2],
        flash_power: power,
        se: Sound {
            name: "hit".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// 1: many flashes, 2: without frames, 3: a flash long before its end, 4: timings that are
/// not in order or beyond the end, 5: one frame
fn animations() -> Vec<Animation> {
    const TARGET: i32 = AnimationTiming::FLASH_SCOPE_TARGET;
    const SCREEN: i32 = AnimationTiming::FLASH_SCOPE_SCREEN;
    let animation = |id, frames, timings: Vec<AnimationTiming>| Animation {
        id,
        animation_name: "fire".into(),
        frames: vec![AnimationFrame::default(); frames],
        timings: (1..)
            .zip(timings)
            .map(|(id, timing)| AnimationTiming { id, ..timing })
            .collect(),
        ..Default::default()
    };
    vec![
        animation(
            1,
            20,
            vec![
                timing(1, TARGET, [31, 0, 5], 31),
                timing(1, SCREEN, [0, 31, 5], 20),
                timing(4, TARGET, [3, 9, 30], 7),
                timing(5, AnimationTiming::FLASH_SCOPE_NOTHING, [1, 2, 3], 31),
                timing(12, SCREEN, [8, 8, 8], 31),
                timing(20, TARGET, [31, 31, 31], 31),
            ],
        ),
        animation(2, 0, vec![timing(1, SCREEN, [31, 31, 31], 31)]),
        animation(3, 30, vec![timing(2, SCREEN, [31, 31, 31], 31)]),
        animation(
            4,
            8,
            vec![
                timing(6, SCREEN, [1, 1, 1], 9),
                timing(2, SCREEN, [20, 20, 20], 31),
                timing(2, TARGET, [30, 20, 20], 28),
                timing(9, TARGET, [30, 20, 20], 28),
                timing(0, TARGET, [30, 20, 20], 28),
            ],
        ),
        animation(5, 1, vec![timing(1, TARGET, [31, 31, 31], 31)]),
    ]
}

#[test]
fn battle_animations() {
    let show = EventCommand::SHOW_BATTLE_ANIMATION;
    let flash = EventCommand::FLASH_SCREEN;
    let commands = vec![
        // The player, an event, this event, the vehicles; the last is over all of the screen
        command(show, &[1, 10001, 1, 0]),
        count(1),
        command(show, &[4, 2, 1, 0]),
        count(1),
        command(show, &[1, 10005, 1, 0]),
        command(show, &[3, 10002, 1, 0]),
        command(show, &[5, 10004, 1, 0]),
        command(show, &[4, 10001, 1, 1]),
        count(1),
        // Without waiting; the next one takes its place
        command(show, &[1, 2, 0, 0]),
        wait(2),
        command(show, &[4, 10001, 0, 0]),
        wait(1),
        // It ends the other flashes
        command(flash, &[31, 31, 31, 31, 20, 0]),
        command(EventCommand::FLASH_SPRITE, &[10001, 31, 31, 31, 31, 20, 0]),
        command(EventCommand::FLASH_SPRITE, &[2, 31, 31, 31, 31, 20, 0]),
        wait(20),
        // Without frames
        command(show, &[2, 10001, 1, 0]),
        count(1),
        // Wrong animations and characters
        command(show, &[1, 10001, 0, 0]),
        wait(1),
        command(show, &[0, 10001, 1, 0]),
        command(show, &[99, 10001, 1, 0]),
        wait(1),
        command(show, &[1, 77, 1, 0]),
        command(show, &[1, 0, 1, 0]),
        count(1),
        // An event that is not there any more is one that the animation can still have
        command(show, &[1, 2, 0, 0]),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    for ldb_id in ENGINES {
        let mut database = database_of(ldb_id);
        database.animations = animations();
        let events = vec![
            script(commands.clone()),
            event(2, 5, 5, EventPage::TRIGGER_ACTION, vec![]),
        ];
        let game = compare_with_original(&Case {
            frames: 600,
            ..Case::new("animations", &database, vec![map_with(events)])
        });
        assert_eq!(game.variables.get(1), 5);
    }
}

/// The interpreter of a common event has no "this event" until an event calls it.
#[test]
fn battle_animation_of_a_common_event() {
    let show = EventCommand::SHOW_BATTLE_ANIMATION;
    let mut database = database_of(2003);
    database.animations = animations();
    database.commonevents = vec![common_event(
        1,
        CommonEvent::TRIGGER_PARALLEL,
        0,
        vec![command(show, &[1, 10005, 1, 0]), count(1), wait(9)],
    )];
    compare_with_original(&Case {
        frames: 200,
        ..Case::new("animation_common", &database, vec![map_with(vec![])])
    });
}

/// A teleport ends an animation. The quick one of a vehicle does not, but the event is gone.
#[test]
fn battle_animation_and_the_next_map() {
    let show = EventCommand::SHOW_BATTLE_ANIMATION;
    let teleports = [
        vec![
            command(show, &[1, 2, 0, 0]),
            wait(1),
            command(EventCommand::TELEPORT, &[2, 7, 8]),
        ],
        vec![
            command(EventCommand::ENTER_EXIT_VEHICLE, &[]),
            command(show, &[1, 2, 0, 0]),
            wait(1),
            command(EventCommand::SET_VEHICLE_LOCATION, &[2, 0, 2, 7, 8]),
        ],
    ];
    for ldb_id in ENGINES {
        for commands in &teleports {
            let mut database = database_of(ldb_id);
            database.animations = animations();
            database.system.airship_name = "a".into();
            let mut tree = tree();
            tree.start.airship_map_id = 1;
            let maps = vec![
                map_with(vec![
                    script(commands.clone()),
                    event(2, 5, 5, EventPage::TRIGGER_ACTION, vec![]),
                ]),
                map_with(vec![event(4, 5, 5, EventPage::TRIGGER_ACTION, vec![])]),
            ];
            let game = compare_with_original(&Case {
                frames: 400,
                tree,
                ..Case::new("animation_teleport", &database, maps)
            });
            assert_eq!(game.map_id(), 2);
        }
    }
}

/// Locks, scrolls and returns, also beyond the edges of the map and while the player walks.
#[test]
fn pan_the_screen() {
    let pan = EventCommand::PAN_SCREEN;
    let commands = vec![
        command(pan, &[2, 0, 5, 4, 1]),
        count(1),
        command(pan, &[2, 1, 3, 6, 1]),
        // Two directions at the same time
        command(pan, &[2, 2, 4, 3, 0]),
        command(pan, &[2, 3, 7, 1, 0]),
        wait(3),
        // The wait is for all that is left
        command(pan, &[2, 3, 1, 5, 1]),
        count(1),
        command(pan, &[3, 0, 0, 2, 1]),
        count(1),
        command(pan, &[0, 0, 0, 0, 1]),
        command(EventCommand::MOVE_EVENT, &[10001, 6, 0, 1, 1, 1, 2, 1]),
        command(EventCommand::PROCEED_WITH_MOVEMENT, &[]),
        command(pan, &[2, 1, 2, 9, 1]),
        command(pan, &[2, 1, 2, -4, 1]),
        command(pan, &[1, 0, 0, 0, 1]),
        command(EventCommand::MOVE_EVENT, &[10001, 6, 0, 1, 3, 3, 0]),
        command(EventCommand::PROCEED_WITH_MOVEMENT, &[]),
        command(pan, &[2, 0, 40, 6, 1]),
        command(pan, &[2, 3, 40, 6, 1]),
        command(pan, &[3, 0, 0, 6, 0]),
        wait(2),
        // Unknown kinds
        command(pan, &[4, 1, 2, 3, 1]),
        command(pan, &[9, 1, 2, 3, 1]),
        command(pan, &[2, 7, 2, 5, 1]),
        count(1),
        command(pan, &[2, 2, 10, 5, 0]),
        command(EventCommand::TELEPORT, &[2, 3, 3]),
        wait(5),
        command(pan, &[2, 1, 4, 5, 1]),
    ];
    let runs = [
        (2000, lcf::Map::SCROLL_TYPE_NONE),
        (2003, lcf::Map::SCROLL_TYPE_BOTH),
    ];
    for (ldb_id, loops) in runs {
        let database = database_of(ldb_id);
        let mut map = map_of_size(40, 30, vec![script(commands.clone())]);
        map.scroll_type = loops;
        let game = compare_with_original(&Case {
            frames: 1800,
            tree: in_the_middle(),
            keys: |frame| if frame > 1500 { walk(frame) } else { vec![] },
            ..Case::new("pan", &database, vec![map, map_of_size(30, 30, vec![])])
        });
        assert_eq!((game.map_id(), game.variables.get(1)), (2, 4));
    }
}

/// Reading the map: the place of the party, terrain and events at places from constants and
/// variables, inside and outside of the map.
#[test]
fn places_of_the_map() {
    let (terrain, event_id) = (EventCommand::STORE_TERRAIN_ID, EventCommand::STORE_EVENT_ID);
    let commands = vec![
        command(EventCommand::MEMORIZE_LOCATION, &[1, 2, 3]),
        // The same variable for all, and wrong ones
        command(EventCommand::MEMORIZE_LOCATION, &[4, 4, 4]),
        command(EventCommand::MEMORIZE_LOCATION, &[0, -1, 5]),
        command(terrain, &[0, 0, 0, 10]),
        command(terrain, &[0, 3, 3, 11]),
        command(terrain, &[0, 4, 3, 12]),
        command(terrain, &[0, -1, 5, 13]),
        command(terrain, &[0, 20, 5, 14]),
        command(terrain, &[0, 5, 15, 15]),
        command(terrain, &[1, 2, 3, 16]),
        set_variable(20, 5),
        set_variable(21, 6),
        command(event_id, &[0, 5, 6, 17]),
        command(event_id, &[1, 20, 21, 18]),
        command(event_id, &[0, 1, 1, 19]),
        command(event_id, &[0, 99, -1, 22]),
        // Several events, one of them without a page
        command(event_id, &[0, 7, 7, 23]),
        command(event_id, &[0, 9, 9, 24]),
        command(event_id, &[0, 8, 3, 0]),
        wait(1),
        command(EventCommand::ERASE_EVENT, &[]),
        command(event_id, &[0, 8, 3, 25]),
        // A page of the third event waits for a variable
        command(EventCommand::MEMORIZE_LOCATION, &[30, 31, 32]),
        wait(1),
    ];
    for ldb_id in ENGINES {
        let mut database = database_of(ldb_id);
        database.terrains.push(Terrain {
            id: 2,
            ..Default::default()
        });
        let mut events = vec![
            script(commands.clone()),
            event(2, 5, 6, EventPage::TRIGGER_ACTION, vec![]),
            event(3, 7, 7, EventPage::TRIGGER_ACTION, vec![]),
            event(4, 7, 7, EventPage::TRIGGER_ACTION, vec![]),
            event(5, 9, 9, EventPage::TRIGGER_PARALLEL, vec![count(33)]),
        ];
        let condition = &mut events[4].pages[0].condition;
        condition.flags.variable = true;
        condition.variable_id = 5;
        condition.variable_value = 1;
        database.chipsets[0].terrain_data[7] = 2;
        let mut map = map_with(events);
        // Another terrain at 3, 3 and nothing known at 4, 3
        map.lower_layer[3 * 20 + 3] = BLOCK_E as i16 + 1;
        let mut tree = tree();
        tree.start.party_x = 2;
        tree.start.party_y = 1;
        compare_with_original(&Case {
            tree,
            ..Case::new("places", &database, vec![map])
        });
    }
}

/// Tiles that take the place of others change where one can walk. Another chipset too.
#[test]
fn tiles_and_chipsets() {
    let (tile, tileset) = (
        EventCommand::TILE_SUBSTITUTION,
        EventCommand::CHANGE_MAP_TILESET,
    );
    let commands = vec![
        wait(20),
        // The ground becomes a wall and comes back; other tiles stay as they are
        command(tile, &[0, 0, 1]),
        wait(20),
        command(tile, &[0, 1, 0]),
        command(tile, &[0, 3, 1]),
        wait(20),
        // Upper layer
        command(tile, &[1, 0, 1]),
        wait(20),
        command(tile, &[1, 1, 2]),
        command(tile, &[1, 2, 300]),
        command(tile, &[0, 200, 1]),
        command(tile, &[0, -1, 1]),
        wait(20),
        command(tileset, &[2]),
        wait(20),
        command(tileset, &[2]),
        command(tileset, &[1]),
        wait(20),
        // There is none: the passages stay, the terrain does not, and 0 changes nothing
        command(tileset, &[2]),
        command(EventCommand::STORE_TERRAIN_ID, &[0, 3, 3, 1]),
        command(tileset, &[9]),
        command(EventCommand::STORE_TERRAIN_ID, &[0, 3, 3, 2]),
        wait(20),
        command(tileset, &[0]),
        command(EventCommand::STORE_TERRAIN_ID, &[0, 3, 3, 3]),
        wait(10),
        command(tileset, &[1]),
        command(EventCommand::TELEPORT, &[1, 5, 5]),
    ];
    for ldb_id in ENGINES {
        let mut database = database_of(ldb_id);
        database.chipsets[0].passable_data_upper[1] = 0;
        let mut second = database.chipsets[0].clone();
        second.id = 2;
        second.passable_data_lower = vec![2; 162];
        second.terrain_data = vec![3; 144];
        database.chipsets.push(second);
        let mut parallel = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands.clone());
        parallel.pages[0]
            .event_commands
            .push(command(EventCommand::ERASE_EVENT, &[]));
        let mut events = vec![parallel];
        for id in 2..=12 {
            let mut event = event(id, id, id, EventPage::TRIGGER_ACTION, vec![]);
            event.pages[0].move_type = EventPage::MOVE_TYPE_RANDOM;
            event.pages[0].move_frequency = 8;
            events.push(event);
        }
        let game = compare_with_original(&Case {
            frames: 1500,
            tree: in_the_middle(),
            keys: walk,
            ..Case::new("tiles", &database, vec![map_of_size(40, 30, events)])
        });
        assert_eq!([1, 2, 3].map(|id| game.variables.get(id)), [3, 1, 1]);
    }
}

/// Which troop comes, and in 2003 who has the advantage, are random. The scene of the battle
/// is not there yet, so each game ends with its first encounter.
#[test]
fn encounters() {
    type Change = fn(&mut Database, &mut TreeMap);
    let no_change: Change = |_, _| {};
    let changes: [Change; 9] = [
        no_change,
        // Only in some places
        |database, _| {
            database.troops[0].terrain_set = vec![true, false];
            database.troops[1].terrain_set = vec![false];
            database.troops[3].terrain_set = vec![false, true];
        },
        // Areas of the map
        |_, tree| {
            let area = |id, area_rect| MapInfo {
                id,
                r#type: TreeMap::MAP_TYPE_AREA,
                parent_map: 1,
                area_rect,
                encounters: encounter_list(&[3, 4]),
                ..Default::default()
            };
            tree.maps[1].encounters = encounter_list(&[1, 77]);
            let areas = [[0, 0, 40, 30], [30, 25, 40, 30], [0, 0, 5, 5]];
            for (id, [l, t, r, b]) in (10..).zip(areas) {
                tree.maps.push(area(id, lcf::Rect { l, t, r, b }));
            }
        },
        // The advantages
        |database, _| set_advantages(database, [50, 50, 50, 50]),
        |database, _| set_advantages(database, [0, 0, 100, 50]),
        |database, _| set_advantages(database, [100, 50, 50, 50]),
        |database, _| {
            set_advantages(database, [0, 0, 0, 0]);
            for terrain in &mut database.terrains {
                terrain.special_flags.back_enemies = false;
                terrain.special_flags.lateral_party = false;
            }
        },
        |database, _| {
            set_advantages(database, [50, 50, 50, 50]);
            database.system.easyrpg_use_rpg2k_battle_system = true;
        },
        // None
        |_, tree| tree.maps[1].encounters.clear(),
    ];
    for ldb_id in ENGINES {
        for (number, change) in changes.iter().enumerate() {
            let mut database = database_of(ldb_id);
            // Somebody who can win
            let mut actor = lcf::Actor {
                id: 1,
                final_level: 1,
                ..Default::default()
            };
            actor.parameters.maxhp = vec![10];
            database.actors = vec![actor];
            database.terrains.push(Terrain {
                id: 2,
                encounter_rate: 200,
                ..Default::default()
            });
            database.chipsets[0].terrain_data[7] = 2;
            database.troops = (1..=4)
                .map(|id| lcf::Troop {
                    id,
                    ..Default::default()
                })
                .collect();
            let mut tree = in_the_middle();
            tree.maps[1].encounter_steps = 7;
            tree.maps[1].encounters = encounter_list(&[1, 2, 3, 4, 2]);
            change(&mut database, &mut tree);
            let mut map = map_of_size(40, 30, vec![]);
            map.lower_layer[600..1000].fill(BLOCK_E as i16 + 1);
            database.chipsets[0].passable_data_lower[19] = 0xF;
            let game = compare_with_original(&Case {
                frames: 900,
                tree,
                keys: walk,
                ..Case::new("encounters", &database, vec![map])
            });
            let is_last = number + 1 == changes.len();
            let has_battle = game.is_battle_running()
                || game.party.data.battles > 0
                || game.report.missing_scene.is_some();
            assert_eq!(has_battle, !is_last, "{ldb_id} {number}");
        }
    }
}

fn encounter_list(troops: &[i32]) -> Vec<Encounter> {
    (1..)
        .zip(troops)
        .map(|(id, troop_id)| Encounter {
            id,
            troop_id: *troop_id,
        })
        .collect()
}

fn set_advantages(database: &mut Database, rates: [i32; 4]) {
    for terrain in &mut database.terrains {
        terrain.special_flags.back_party = true;
        terrain.special_flags.back_enemies = true;
        terrain.special_flags.lateral_party = true;
        terrain.special_flags.lateral_enemies = true;
        [
            terrain.special_back_party,
            terrain.special_back_enemies,
            terrain.special_lateral_party,
            terrain.special_lateral_enemies,
        ] = rates;
    }
}

/// The steps between encounters that a command sets
#[test]
fn encounter_steps() {
    let steps = EventCommand::CHANGE_ENCOUNTER_STEPS;
    for ldb_id in ENGINES {
        for list in [&[0, 30][..], &[-5, 4000], &[1]] {
            let mut database = database_of(ldb_id);
            database.troops = vec![lcf::Troop {
                id: 1,
                ..Default::default()
            }];
            let mut tree = in_the_middle();
            tree.maps[1].encounters = encounter_list(&[1]);
            tree.maps[1].encounter_steps = 500;
            let mut commands = Vec::new();
            for value in list {
                commands.push(wait(30));
                commands.push(command(steps, &[*value]));
            }
            commands.push(command(EventCommand::ERASE_EVENT, &[]));
            let events = vec![event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands)];
            compare_with_original(&Case {
                frames: 900,
                tree,
                keys: walk,
                ..Case::new("steps", &database, vec![map_of_size(40, 30, events)])
            });
        }
    }
}

/// The panorama of a map, scrolling with the map or by itself
fn with_panorama(map: &lcf::Map, name: &str, horizontal: Scroll, vertical: Scroll) -> lcf::Map {
    let speed = |scroll| match scroll {
        Scroll::Auto(speed) => speed,
        _ => 0,
    };
    lcf::Map {
        parallax_flag: true,
        parallax_name: name.into(),
        parallax_loop_x: horizontal != Scroll::Fixed,
        parallax_auto_loop_x: matches!(horizontal, Scroll::Auto(_)),
        parallax_sx: speed(horizontal),
        parallax_loop_y: vertical != Scroll::Fixed,
        parallax_auto_loop_y: matches!(vertical, Scroll::Auto(_)),
        parallax_sy: speed(vertical),
        ..map.clone()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Scroll {
    Fixed,
    Loop,
    Auto(i32),
}

/// `CHANGE_PBG` with scrolling in both directions
fn change_panorama(name: &str, horizontal: Scroll, vertical: Scroll) -> EventCommand {
    let parameters = |scroll| match scroll {
        Scroll::Fixed => [0, 0, 0],
        Scroll::Loop => [1, 0, 3],
        Scroll::Auto(speed) => [1, 1, speed],
    };
    let ([x, auto_x, speed_x], [y, auto_y, speed_y]) =
        (parameters(horizontal), parameters(vertical));
    text_command(
        EventCommand::CHANGE_PBG,
        0,
        name,
        &[x, y, auto_x, speed_x, auto_y, speed_y],
    )
}

fn panoramas() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("Panorama/sky.png", files::png(320, 240)),
        ("Panorama/large.png", files::png(400, 310)),
        ("Panorama/small.png", files::png(80, 100)),
        ("Panorama/wide.bmp", files::bmp(340, 100, 8)),
        ("Panorama/high.xyz", files::xyz(50, 330, 768 + 50 * 330)),
    ]
}

/// The position of a panorama depends on its size, the size of the map, where the map is and
/// what was there before.
#[test]
fn panoramas_of_maps() {
    use Scroll::{Auto, Fixed, Loop};
    let kinds = [
        ("sky", Fixed, Fixed),
        ("large", Fixed, Fixed),
        ("large", Fixed, Loop),
        // The same picture is not set up again
        ("large", Loop, Fixed),
        ("small", Fixed, Auto(3)),
        ("wide", Fixed, Fixed),
        ("wide", Auto(-4), Fixed),
        ("high", Fixed, Fixed),
        ("high", Auto(8), Auto(-8)),
        ("", Fixed, Fixed),
        ("missing", Fixed, Fixed),
        ("missing", Auto(0), Auto(1)),
        ("sky", Loop, Loop),
    ];
    let (none, both) = (lcf::Map::SCROLL_TYPE_NONE, lcf::Map::SCROLL_TYPE_BOTH);
    for ldb_id in ENGINES {
        for (width, height, loops) in [(40, 30, none), (30, 25, both)] {
            let database = database_of(ldb_id);
            let map = |number: i32| {
                let commands = vec![
                    wait(4),
                    command(
                        EventCommand::MOVE_EVENT,
                        &[10001, 8, 0, 1, number % 4, 1, 2, (number + 1) % 4],
                    ),
                    wait(6),
                    command(
                        EventCommand::TELEPORT,
                        &[number % 14 + 1, 5 + number, 7 + number % 5],
                    ),
                ];
                let mut map = map_of_size(width, height, vec![script(commands)]);
                map.scroll_type = loops;
                map
            };
            let mut maps = vec![map(1)];
            for (number, (name, horizontal, vertical)) in (2..).zip(kinds) {
                maps.push(with_panorama(&map(number), name, horizontal, vertical));
            }
            let mut tree = tree();
            tree.start.party_x = 12;
            tree.start.party_y = 12;
            let info = |id| MapInfo {
                id,
                r#type: 1,
                ..tree.maps[1].clone()
            };
            let added: Vec<_> = (10..=14).map(info).collect();
            tree.maps.extend(added);
            let game = compare_with_original(&Case {
                frames: 980,
                tree,
                files: panoramas(),
                ..Case::new("panoramas", &database, maps)
            });
            assert!(game.map_id() < 5, "it comes back to the first maps");
        }
    }
}

/// Another panorama by command, also while the screen is erased, and back to the one of the
/// map by a teleport
#[test]
fn panorama_changes() {
    use Scroll::{Auto, Fixed, Loop};
    let commands = |target| {
        vec![
            wait(5),
            change_panorama("large", Fixed, Fixed),
            wait(5),
            change_panorama("large", Auto(5), Auto(-2)),
            wait(5),
            change_panorama("high", Auto(5), Fixed),
            wait(3),
            change_panorama("wide", Fixed, Auto(6)),
            wait(3),
            change_panorama("", Loop, Loop),
            wait(3),
            change_panorama("sky", Loop, Loop),
            wait(3),
            command(EventCommand::ERASE_SCREEN, &[0]),
            change_panorama("small", Fixed, Fixed),
            wait(3),
            change_panorama("none", Auto(7), Auto(7)),
            wait(3),
            command(EventCommand::SHOW_SCREEN, &[0]),
            change_panorama("large", Fixed, Fixed),
            command(EventCommand::TELEPORT, &[target, 9, 25]),
        ]
    };
    for ldb_id in ENGINES {
        let database = database_of(ldb_id);
        let map = |target| {
            let mut parallel = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands(target));
            parallel.pages[0]
                .event_commands
                .push(command(EventCommand::ERASE_EVENT, &[]));
            map_of_size(40, 30, vec![parallel])
        };
        let maps = vec![
            map(2),
            with_panorama(&map(3), "high", Fixed, Fixed),
            with_panorama(&map(1), "large", Auto(2), Auto(2)),
        ];
        compare_with_original(&Case {
            frames: 900,
            tree: in_the_middle(),
            files: panoramas(),
            keys: walk,
            ..Case::new("panorama_changes", &database, maps)
        });
    }
}

/// The size of a panorama stays for the next game. It shows when the map has none.
#[test]
fn panorama_of_the_last_game() {
    use Scroll::{Auto, Fixed};
    let title = vec![wait(9), command(EventCommand::RETURNTO_TITLE_SCREEN, &[])];
    for ldb_id in ENGINES {
        for (name, horizontal) in [("large", Fixed), ("high", Auto(4)), ("", Fixed)] {
            let database = database_of(ldb_id);
            let commands = [
                vec![change_panorama(name, horizontal, Auto(5))],
                title.clone(),
            ];
            let map = map_of_size(40, 30, vec![script(commands.concat())]);
            compare_with_original(&Case {
                frames: 600,
                tree: in_the_middle(),
                files: panoramas(),
                title: true,
                keys: |frame| match frame {
                    110 | 150 | 200 => vec![Button::Decision],
                    _ => vec![],
                },
                ..Case::new(
                    "panorama_title",
                    &database,
                    vec![with_panorama(&map, "sky", Fixed, Fixed)],
                )
            });
        }
    }
}

/// Image files of all kinds, good and damaged. Their size shows in how far they scroll.
#[test]
fn image_files() {
    let images = image_list();
    let paths: Vec<_> = (0..images.len())
        .map(|number| format!("Panorama/i{number}.png"))
        .collect();
    let mut commands = Vec::new();
    for number in 0..images.len() {
        commands.push(change_panorama(
            &format!("i{number}"),
            Scroll::Auto(9),
            Scroll::Auto(9),
        ));
        commands.push(count(1));
        commands.push(wait(0));
    }
    // Images with more than 256 colors are only for the patch
    for (ldb_id, options) in [(2000, &[][..]), (2003, &["--patch-maniac"])] {
        let files = (paths.iter())
            .zip(&images)
            .map(|(path, bytes)| (path.as_str(), bytes.clone()));
        let database = database_of(ldb_id);
        let game = compare_with_original(&Case {
            frames: 300,
            options,
            files: files.collect(),
            ..Case::new(
                "images",
                &database,
                vec![map_with(vec![script(commands.clone())])],
            )
        });
        assert_eq!(game.variables.get(1), images.len() as i32);
    }
}

fn image_list() -> Vec<Vec<u8>> {
    const W: u32 = 37;
    const H: u32 = 29;
    let end: (&[u8; 4], &[u8]) = (b"IEND", &[]);
    let palette: (&[u8; 4], &[u8]) = (b"PLTE", &[7; 12]);
    let mut images = Vec::new();
    let mut add = |image: Vec<u8>| images.push(image);

    // Every kind of pixel
    for (color_type, depths, channels) in [
        (0, &[1, 2, 4, 8, 16, 3][..], 1),
        (2, &[8, 16, 4], 3),
        (3, &[1, 2, 4, 8, 16], 1),
        (4, &[8, 16, 4], 2),
        (6, &[8, 16], 4),
        (1, &[8], 1),
        (7, &[8], 1),
    ] {
        for depth in depths {
            let bits = u32::from(*depth) * channels;
            let data = files::deflate(&files::png_lines(W, H, bits));
            let header = files::png_header(W, H, *depth, color_type);
            add(files::png_of(&[
                (b"IHDR", &header),
                palette,
                (b"IDAT", &data),
                end,
            ]));
        }
    }

    let header = files::png_header(W, H, 8, 3);
    let lines = files::png_lines(W, H, 8);
    let data = files::deflate(&lines);
    let header: (&[u8; 4], &[u8]) = (b"IHDR", &header);
    let content: (&[u8; 4], &[u8]) = (b"IDAT", &data);
    let png = |chunks: &[(&[u8; 4], &[u8])]| files::png_of(chunks);
    let good = png(&[header, palette, content, end]);

    // Chunks that are missing, twice, unknown or in another order
    add(png(&[header, content, end]));
    add(png(&[header, palette, end]));
    add(png(&[header, palette, content]));
    add(png(&[palette, content, end]));
    add(png(&[header, header, palette, content, end]));
    add(png(&[header, palette, palette, content, end]));
    add(png(&[header, palette, content, palette, end]));
    add(png(&[header, content, palette, end]));
    add(png(&[header, palette, (b"ABCD", b"x"), content, end]));
    add(png(&[header, palette, (b"abCd", b"x"), content, end]));
    add(png(&[header, palette, (b"a1Cd", b"x"), content, end]));
    add(png(&[header, palette, (b"tRNS", &[0; 3]), content, end]));
    add(png(&[header, palette, (b"tRNS", &[0; 300]), content, end]));
    add(png(&[header, palette, content, (b"tEXt", b"a\0b"), end]));
    add(png(&[header, palette, content, (b"ABCD", b"x"), end]));
    add(png(&[header, palette, content, header, end]));
    add(png(&[header, palette, content, content, end]));
    add(png(&[header, palette, (b"IDAT", &[]), content, end]));
    let (first, second) = data.split_at(data.len() / 2);
    let (first, second): ((&[u8; 4], _), (&[u8; 4], _)) = ((b"IDAT", first), (b"IDAT", second));
    add(png(&[header, palette, first, second, end]));
    add(png(&[header, palette, first, end]));
    add(png(&[
        header,
        palette,
        first,
        (b"tEXt", b"a\0b"),
        second,
        end,
    ]));
    for name in [b"abCd", b"ABCD"] {
        let mut changed = png(&[header, palette, content, (name, b"x"), end]);
        let length = changed.len();
        changed[length - 13] ^= 1;
        add(changed);
    }
    let gray = files::png_header(W, H, 8, 0);
    add(png(&[(b"IHDR", &gray), palette, palette, content, end]));
    add(png(&[(b"IHDR", &gray), (b"PLTE", b"1234"), content, end]));
    // Palettes
    for length in [0, 3, 4, 768, 771] {
        let colors = vec![5; length];
        add(png(&[header, (b"PLTE", &colors), content, end]));
    }

    // Damaged headers
    for (position, byte) in [
        (0, 0x80),
        (2, 0x10),
        (3, 0),
        (7, 0),
        (10, 1),
        (11, 1),
        (12, 1),
        (12, 2),
    ] {
        let mut changed = header.1.to_vec();
        changed[position] = byte;
        add(png(&[(b"IHDR", &changed), palette, content, end]));
    }
    add(png(&[(b"IHDR", &header.1[..12]), palette, content, end]));

    // Interlaced, with enough lines and with too few
    for (width, height, count) in [(W, H, 4000), (3, 3, 4000), (1, 9, 4000), (W, H, 100)] {
        let mut interlaced = files::png_header(width, height, 8, 3);
        interlaced[12] = 1;
        let data = files::deflate(&vec![0; count]);
        let header: (&[u8; 4], &[u8]) = (b"IHDR", &interlaced);
        add(png(&[header, palette, (b"IDAT", &data), end]));
    }

    // Damaged pixels
    let line = W as usize + 1;
    for (length, filter) in [
        (lines.len() - 1, 0),
        (lines.len() - line, 0),
        (lines.len() + 1, 0),
        (lines.len() + 5000, 0),
        (lines.len(), 1),
        (lines.len(), 4),
        (lines.len(), 5),
        (0, 0),
    ] {
        let mut changed = vec![0; length];
        if let Some(byte) = changed.get_mut(line * 3) {
            *byte = filter;
        }
        let data = files::deflate(&changed);
        add(png(&[header, palette, (b"IDAT", &data), end]));
    }
    // More lines than necessary, but the data has no end
    for rest in [&[][..], &[0]] {
        let longer = [&lines[..], &[0; 5]].concat();
        let length = longer.len() as u16;
        let sizes = [length.to_le_bytes(), (!length).to_le_bytes()].concat();
        let stored = [&[0x78, 1, 0][..], &sizes, &longer].concat();
        add(png(&[
            header,
            palette,
            (b"IDAT", &stored),
            (b"IDAT", rest),
            end,
        ]));
    }
    // The colour of a pixel that the palette does not have
    let mut changed = lines.clone();
    changed[5] = 200;
    let data = files::deflate(&changed);
    add(png(&[header, palette, (b"IDAT", &data), end]));
    // The sum at the end of the data, its beginning, and more after it
    let last = content.1.len() - 1;
    for (position, byte) in [(last, 0xAB), (0, 0), (1, 0x02), (2, 0xFF)] {
        let mut changed = content.1.to_vec();
        changed[position] = byte;
        add(png(&[header, palette, (b"IDAT", &changed), end]));
    }
    let longer = [content.1, b"rest"].concat();
    add(png(&[header, palette, (b"IDAT", &longer), end]));
    add(png(&[
        header,
        palette,
        (b"IDAT", &content.1[..last - 3]),
        end,
    ]));

    // One byte after the other, and all lengths near the borders of the chunks
    for position in [
        0,
        1,
        7,
        8,
        11,
        15,
        20,
        30,
        34,
        40,
        50,
        60,
        70,
        good.len() - 5,
    ] {
        let mut changed = good.clone();
        changed[position] ^= 0x20;
        add(changed);
    }
    // Not in the last checksum: the original then compares it with memory that nobody wrote
    for length in [0, 3, 8, 20, 33, 45, 57, 70, good.len() - 12, good.len() - 6] {
        add(good[..length].to_vec());
    }
    add([&good[..], b"rest"].concat());
    // Damaged chunks that nobody needs
    let mut changed = png(&[header, palette, (b"abCd", b"x"), content, end]);
    let position = changed.windows(4).position(|name| name == b"abCd").unwrap();
    changed[position + 4] ^= 1;
    add(changed);

    // Bitmaps
    let (w, h) = (W as i32, H as i32);
    for (width, height, depth) in [
        (w, h, 8),
        (w, h, 4),
        (w, h, 1),
        (w, h, 16),
        (w, h, 24),
        (w, h, 32),
        (w, -h, 8),
        (0, h, 8),
        (w, 0, 8),
    ] {
        add(files::bmp(width, height, depth));
    }
    let good = files::bmp(w, h, 8);
    // Planes, compression, colors, width, size of the header
    for (position, byte) in [
        (26, 2),
        (30, 1),
        (30, 2),
        (46, 100),
        (47, 2),
        (14, 12),
        (14, 0),
        (14, 124),
        (1, b'N'),
    ] {
        let mut changed = good.clone();
        changed[position] = byte;
        add(changed);
    }
    for length in [2, 53, 63] {
        add(good[..length].to_vec());
    }
    // The old header with 16 bits for each number
    let mut old = good.clone();
    old[14] = 12;
    old[18..20].copy_from_slice(&(W as u16).to_le_bytes());
    old[20..22].copy_from_slice(&(H as u16).to_le_bytes());
    old[22..26].copy_from_slice(&[1, 0, 8, 0]);
    add(old);

    let pixels = 768 + (W * H) as usize;
    for length in [pixels, pixels - 1, 768, 5, 0, pixels + 1, pixels + 9000] {
        add(files::xyz(W as u16, H as u16, length));
    }
    let good = files::xyz(W as u16, H as u16, pixels);
    for length in [4, 7, 8, 9, 20, good.len() - 1] {
        add(good[..length].to_vec());
    }
    add(files::xyz(0, 9, 768));
    add(files::xyz(9, 0, 768));
    for (position, byte) in [(4, 0), (8, 0), (good.len() - 1, 0xAB)] {
        let mut changed = good.clone();
        changed[position] = byte;
        add(changed);
    }
    add([&good[..], b"rest"].concat());
    add(b"nothing of that".to_vec());
    images
}

/// The patch "encounter alert" tells the event of the game instead of a battle.
#[test]
fn encounter_alert_patch() {
    let mut database = database_of(2003);
    database.troops = (1..=7)
        .map(|id| lcf::Troop {
            id,
            ..Default::default()
        })
        .collect();
    let mut tree = in_the_middle();
    tree.maps[1].encounter_steps = 3;
    tree.maps[1].encounters = encounter_list(&[7, 6, 5, 4, 3, 2, 1]);
    // An event that waits for the switch and clears it
    let clear = command(EventCommand::CONTROL_SWITCHES, &[0, 9, 9, 1]);
    let mut event = event(1, 5, 5, EventPage::TRIGGER_PARALLEL, vec![count(30), clear]);
    let condition = &mut event.pages[0].condition;
    condition.flags.switch_a = true;
    condition.switch_a_id = 9;
    let maps = vec![map_of_size(40, 30, vec![event])];

    for (options, variable_id) in [
        (&["--patch-encounter-alert", "-var", "7", "-sw", "9"][..], 7),
        (&["--patch-encounter-alert", "-sw", "0"], 3355),
    ] {
        let game = compare_with_original(&Case {
            frames: 1000,
            tree: tree.clone(),
            keys: walk,
            options,
            ..Case::new("alert", &database, maps.clone())
        });
        assert_ne!(game.variables.get(variable_id), 0);
        assert_eq!(game.variables.get(30) > 5, variable_id == 7);
    }
}

/// With the Maniac patch a longer command has flags instead of "wait".
#[test]
fn pan_with_the_maniac_patch() {
    let pan = EventCommand::PAN_SCREEN;
    let commands = vec![
        command(pan, &[2, 0, 3, 4, 1]),
        command(pan, &[2, 1, 3, 4, 1, 0]),
        command(pan, &[2, 1, 3, 4, 2, 0]),
        wait(3),
        command(pan, &[0, 0, 0, 0, 1, 0]),
        count(1),
        command(pan, &[1, 0, 0, 0, 1, 0]),
        command(pan, &[3, 0, 0, 2, 3, 0]),
        count(1),
    ];
    let database = database_of(2003);
    let game = compare_with_original(&Case {
        frames: 300,
        tree: in_the_middle(),
        options: &["--patch-maniac"],
        ..Case::new(
            "pan_maniac",
            &database,
            vec![map_of_size(40, 30, vec![script(commands)])],
        )
    });
    assert_eq!(game.variables.get(1), 2);
}
