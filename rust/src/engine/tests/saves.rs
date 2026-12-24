//! Saving at any moment and going on with the file, in both programs.

use super::super::game::Game;
use super::drawing_effects::{self, ENGLISH_2003, picture_files, show};
use super::drawing_map::{images, mixed_map, person, start_at, tint, walk, with_images};
use super::messages::{self, line, message};
use super::state::party_database;
use super::*;
use crate::lcf::{Save, SaveTitle};
use crate::text::Encoding;
use EventCommand as C;
use EventPage as P;

/// Engine and options
const ENGINES: [(&str, i32, &[&str]); 3] = [
    ("2000", 2000, &[]),
    ("2003", 2003, &[]),
    ("2003e", 2003, ENGLISH_2003),
];

/// An event that goes on for ever, in parallel
fn looping(id: i32, commands: Vec<EventCommand>) -> Event {
    event(id, id, 0, P::TRIGGER_PARALLEL, commands)
}

/// Everything that can be in the middle of something: tones, flashes, shakes, weather, pictures,
/// panoramas, animations, timers, routes, and events that wait on several levels.
#[test]
fn all_at_once() {
    let picture = |id, x, zoom, effect: i32| {
        let first = [id, 0, x, 100, id % 2, zoom, 20, 1];
        [&first[..], &[120, 90, 100, 100], &[effect, 6]].concat()
    };
    let moved = |id, x, effect: i32, tenths| {
        let first = [id, 0, x, 60, 0, 50, 60, 0];
        [&first[..], &[50, 100, 150, 0], &[effect, 3], &[tenths, 0]].concat()
    };
    let effects = vec![
        show("small", &picture(1, 40, 100, 0)),
        show("small", &picture(3, 100, 150, 1)),
        show("large", &picture(4, 200, 80, 2)),
        command(C::MOVE_PICTURE, &moved(1, 300, 1, 30)),
        command(C::MOVE_PICTURE, &moved(3, 20, 0, 40)),
        // Never shown
        command(C::MOVE_PICTURE, &moved(6, 20, 0, 40)),
        tint([150, 50, 100, 30], 40),
        command(C::WEATHER_EFFECTS, &[1, 2]),
        command(C::SHAKE_SCREEN, &[3, 6, 60, 0]),
        text_command(C::CHANGE_PBG, 0, "large", &[1, 1, 1, 3, 1, -4]),
        command(C::TIMER_OPERATION, &[0, 0, 40, 0, 0, 0]),
        command(C::TIMER_OPERATION, &[1, 0, 0, 0, 1, 0]),
        command(C::MEMORIZE_BGM, &[]),
        text_command(C::PLAY_BGM, 0, "song", &[1000, 70, 110, 20]),
        command(C::ESCAPE_TARGET, &[1, 3, 4, 1, 7]),
        command(C::TELEPORT_TARGETS, &[0, 1, 2, 3, 0, 0]),
        text_command(C::CHANGE_SYSTEM_GRAPHICS, 0, "other", &[1, 0]),
        command(C::CHANGE_MAP_TILESET, &[2]),
        command(C::TILE_SUBSTITUTION, &[0, 1, 100]),
        command(C::CHANGE_ENCOUNTER_STEPS, &[1000]),
        command(C::CHANGE_SCREEN_TRANSITIONS, &[0, 7]),
        command(C::PAN_SCREEN, &[2, 1, 6, 3, 0]),
        wait(20),
        command(C::SHOW_BATTLE_ANIMATION, &[1, 2, 0, 0]),
        command(C::FLASH_SPRITE, &[10001, 31, 10, 0, 31, 30, 0]),
        command(C::FLASH_SCREEN, &[31, 5, 0, 25, 40, 0]),
        wait(30),
        show("small", &picture(3, 160, 200, 0)),
        command(C::ERASE_PICTURE, &[4]),
        wait(100),
    ];
    // Event 2 calls a common event, which calls a page of event 3
    let calls = vec![
        count(1),
        command(C::CALL_EVENT, &[0, 1, 0]),
        wait(1),
        count(2),
    ];
    let page = vec![wait(3), count(3), wait(2)];
    let common = |id, trigger, commands| common_event(id, trigger, 0, commands);
    let common_events = vec![
        common(
            1,
            CommonEvent::TRIGGER_CALL,
            vec![count(4), command(C::CALL_EVENT, &[1, 3, 1]), wait(1)],
        ),
        common(
            2,
            CommonEvent::TRIGGER_PARALLEL,
            vec![
                command(C::LOOP, &[]),
                text_command(C::WAIT, 1, "", &[4]),
                count_in(1, 5),
                command(C::END_LOOP, &[]),
            ],
        ),
        common(3, CommonEvent::TRIGGER_PARALLEL, vec![count(6)]),
    ];
    // It stops the player for some time
    let foreground = vec![
        wait(15),
        command(
            C::MOVE_EVENT,
            &[4, 5, 0, 1, MoveCommand::MOVE_RIGHT, MoveCommand::FACE_LEFT],
        ),
        command(C::PROCEED_WITH_MOVEMENT, &[]),
        command(C::CONTROL_SWITCHES, &[0, 1, 1, 0]),
        wait(30),
        command(C::ERASE_EVENT, &[]),
    ];
    let mut waits_for_switch = person(6, 9, 9, |page| page.move_type = P::MOVE_TYPE_TOWARD);
    let mut second_page = waits_for_switch.pages[0].clone();
    second_page.condition.flags.switch_a = true;
    second_page.condition.switch_a_id = 1;
    second_page.character_index = 1;
    waits_for_switch.pages.push(second_page);

    // The second one is within the battle animation
    let moments: [&[i32]; 3] = [&[125], &[61, 125, 186], &[61]];
    for ((engine, ldb_id, options), moments) in ENGINES.into_iter().zip(moments) {
        let mut database = with_images(ldb_id);
        database.commonevents = common_events.clone();
        database.animations = vec![drawing_effects::animation(1, "cells")];
        let mut events = vec![
            looping(1, effects.clone()),
            looping(2, calls.clone()),
            event(3, 3, 0, P::TRIGGER_ACTION, page.clone()),
            person(4, 6, 6, |page| {
                page.move_type = P::MOVE_TYPE_CUSTOM;
                page.move_route.repeat = true;
                page.move_route.move_commands = [
                    MoveCommand::MOVE_LEFT,
                    MoveCommand::MOVE_DOWN,
                    MoveCommand::WAIT,
                    MoveCommand::MOVE_RIGHT,
                    MoveCommand::MOVE_UP,
                ]
                .map(move_command)
                .to_vec();
            }),
            event(5, 5, 0, P::TRIGGER_AUTO_START, foreground.clone()),
            waits_for_switch.clone(),
        ];
        events.extend((7..14).map(|id| {
            person(id, id * 2, id % 5 + 4, |page| {
                page.move_type = P::MOVE_TYPE_RANDOM;
                page.move_frequency = 7;
            })
        }));
        let mut files = images();
        files.extend(picture_files());
        let games = save_and_go_on(
            &Case {
                frames: 330,
                keys: walk,
                pixels: Some(1),
                tree: start_at(10, 7),
                files,
                options,
                ..Case::new(
                    &format!("save-all-{engine}"),
                    &database,
                    vec![mixed_map(30, 25, events)],
                )
            },
            moments,
        );
        for game in games {
            assert!(game.variables.get(3) > 1, "the page was called");
        }
    }
}

/// A saved game of which only the title matters
fn listed(hero_name: &str, timestamp: f64, faces: &[(&str, i32)]) -> Vec<u8> {
    let mut title = SaveTitle {
        timestamp,
        hero_name: hero_name.into(),
        hero_level: 7,
        hero_hp: 123,
        ..Default::default()
    };
    let places = [
        (&mut title.face1_name, &mut title.face1_id),
        (&mut title.face2_name, &mut title.face2_id),
        (&mut title.face3_name, &mut title.face3_id),
        (&mut title.face4_name, &mut title.face4_id),
    ];
    for ((name, id), face) in places.into_iter().zip(faces) {
        *name = face.0.into();
        *id = face.1;
    }
    let save = Save {
        title,
        ..Default::default()
    };
    let encoding = Encoding::for_name("1252").unwrap();
    save.write(lcf::Engine::Rm2k3, encoding).unwrap()
}

/// Many saved games, some of them damaged
fn list_of_files() -> Vec<(&'static str, Vec<u8>)> {
    let faces = || {
        let pixel = |x, y| 1 + (x / 7 + y / 5 * 3) % 250;
        let palette: Vec<_> = (0..=255u8).map(|n| [n, n / 2, 255 - n]).collect();
        Image::new(192, 192, &palette, pixel).png()
    };
    let four = [("faces", 0), ("faces", 5), ("faces", 15), ("faces", 9)];
    let mut damaged = listed("Hero", 50000.0, &four);
    // The length of the header
    damaged[0] = 5;
    let mut files = images();
    files.extend([
        ("FaceSet/faces.png", faces()),
        ("Save01.lsd", listed("Hero", 100.25, &four)),
        ("SAVE02.LSD", listed("With a long name", 90.0, &four[1..3])),
        ("Save03.lsd", damaged),
        ("Save05.lsd", listed("", -5.0, &[("", 3), ("faces", 16)])),
        ("save07.lsd", listed("Newest", 200.5, &four[2..])),
        ("Save08.lsd", vec![]),
        ("Save09.lsd", listed("Same", 200.5, &[])),
        ("Save15.lsd", listed("Last", f64::NAN, &four[..1])),
        ("Save16.lsd", listed("Hidden", 300.0, &four[..1])),
        // Never found
        ("Save1.lsd", listed("Hidden", 300.0, &four[..1])),
    ]);
    files
}

/// Steps through the list: one by one, page by page, held, and over both ends
fn through_the_list(frame: i32) -> Vec<Button> {
    let button = match frame % 400 {
        20 | 40 | 48 | 60 | 63 => Button::Down,
        80..150 => Button::Down,
        160 | 175 => Button::Up,
        190 => Button::PageUp,
        205..240 => Button::PageUp,
        250 | 262 => Button::PageDown,
        270..310 => Button::PageDown,
        320 => Button::ScrollDown,
        330 => Button::ScrollUp,
        340..380 => Button::Up,
        // Two buttons at once
        385 => return vec![Button::Down, Button::Up, Button::PageDown, Button::PageUp],
        _ => return vec![],
    };
    vec![button]
}

fn with_terms(ldb_id: i32) -> Database {
    let mut database = with_images(ldb_id);
    let terms = &mut database.terms;
    terms.save_game_message = "Where do you want to save?".into();
    terms.load_game_message = "Which one?".into();
    terms.file = "File".into();
    terms.lvl_short = "L".into();
    terms.hp_short = "H".into();
    let hero = &mut database.actors[0];
    hero.name = "Alex".into();
    hero.face_name = "faces".into();
    hero.face_index = 3;
    database
}

/// The save menu from an event: what it shows, where the cursor is and what is written
#[test]
fn save_menu() {
    let open = || command(C::OPEN_SAVE_MENU, &[]);
    let commands = vec![
        count(1),
        open(),
        count(1),
        wait(3),
        open(),
        count(1),
        wait(2),
        command(C::ERASE_EVENT, &[]),
    ];
    let keys = |frame| match frame {
        400 | 560 => vec![Button::Decision],
        // Up from the newest file
        440 => vec![Button::Up],
        460 => vec![Button::Cancel],
        500 => vec![Button::Decision, Button::Down],
        ..400 => through_the_list(frame),
        _ => vec![],
    };
    for ((engine, ldb_id, options), max_files) in ENGINES.into_iter().zip([15, 1, 20]) {
        let mut database = with_terms(ldb_id);
        database.system.easyrpg_max_savefiles = max_files;
        let script = event(1, 0, 0, P::TRIGGER_AUTO_START, commands.clone());
        let game = compare_with_original(&Case {
            frames: 620,
            keys,
            pixels: Some(1),
            files: list_of_files(),
            options,
            ..Case::new(
                &format!("save-menu-{engine}"),
                &database,
                vec![mixed_map(20, 15, vec![script])],
            )
        });
        assert_eq!(game.variables.get(1), 3, "the event went on");
        assert!(game.system.data.save_count > 0, "{engine}");
    }
}

/// Loads the first moment from the title.
fn load_first(frame: i32) -> Vec<Button> {
    match frame {
        // The cursor is on Continue
        110 | 140 | 190 | 210 => vec![Button::Decision],
        130 => vec![Button::Cancel],
        // From the newest file to a damaged one, which cannot be chosen, and back
        160 | 170 => vec![Button::Up],
        180 | 200 => vec![Button::Down],
        _ => vec![],
    }
}

/// Back in the title loads the other moment.
fn keys_of_title(frame: i32) -> Vec<Button> {
    match frame {
        230 | 265 => vec![Button::Decision],
        245 | 255 => vec![Button::Down],
        _ => load_first(frame),
    }
}

/// Leaves the list that an event has opened. When it comes again, loads the other moment.
fn keys_of_list(frame: i32) -> Vec<Button> {
    match frame {
        230 => vec![Button::Cancel],
        405 | 415 => vec![Button::Down],
        425 => vec![Button::Decision],
        _ => load_first(frame),
    }
}

/// Continue in the title, back to the title or to the list from an event, and cancel
#[test]
fn load_menu() {
    for (engine, ldb_id, options) in ENGINES {
        let database = with_terms(ldb_id);
        // Only the English version of 2003 opens the list
        let leave = match engine {
            "2003e" => C::OPEN_LOAD_MENU,
            _ => C::RETURNTO_TITLE_SCREEN,
        };
        let commands = vec![
            tint([150, 40, 100, 100], 30),
            show(
                "small",
                &[2, 0, 100, 80, 0, 100, 10, 1, 100, 100, 100, 100, 0, 0],
            ),
            text_command(C::CHANGE_SYSTEM_GRAPHICS, 0, "other", &[1, 1]),
            wait(20),
            count(1),
            command(leave, &[]),
            wait(5),
        ];
        let map = mixed_map(20, 15, vec![looping(1, commands)]);
        let name = format!("load-menu-{engine}");
        let mut files = list_of_files();
        files.extend(picture_files());
        let mut case = Case {
            tree: start_at(3, 3),
            options,
            files,
            ..Case::new(&name, &database, vec![map])
        };
        let saves = save_at(&case, &[2, 70]);
        for (name, save) in ["Save04.lsd", "sAvE06.lsd"].into_iter().zip(saves) {
            case.files.push((name, save));
        }
        let (keys, frames, last_scene): (fn(i32) -> Vec<Button>, _, _) = match leave {
            C::OPEN_LOAD_MENU => (keys_of_list, 440, "Load"),
            _ => (keys_of_title, 290, "Title"),
        };
        let game = compare_with_original(&Case {
            title: true,
            frames,
            keys,
            pixels: Some(90),
            ..case
        });
        assert_eq!(scene_at_end(&game), last_scene, "{engine}");
    }
}

/// While the screen goes dark the windows of the list keep their system graphic, also when the
/// saved game has another one.
#[test]
fn list_keeps_its_system_graphic() {
    for (engine, ldb_id, options) in ENGINES {
        let database = with_terms(ldb_id);
        let commands = vec![
            text_command(C::CHANGE_SYSTEM_GRAPHICS, 0, "other", &[1, 1]),
            command(C::ERASE_EVENT, &[]),
        ];
        let map = mixed_map(20, 15, vec![looping(1, commands)]);
        let name = format!("list-keeps-graphic-{engine}");
        let mut files = images();
        files.extend(picture_files());
        let mut case = Case {
            options,
            files,
            ..Case::new(&name, &database, vec![map])
        };
        let saved = save_at(&case, &[10]).remove(0);
        case.files.push(("Save04.lsd", saved));
        compare_with_original(&Case {
            title: true,
            frames: 160,
            keys: |frame| match frame {
                // Continue, then the newest file
                110 | 130 => vec![Button::Decision],
                _ => vec![],
            },
            // The counter is that of the saved game while the screen goes dark
            pixels: Some(1),
            ..case
        });
    }
}

/// Without a saved game, and with one that cannot be read
#[test]
fn nothing_to_load() {
    let maps = || vec![mixed_map(20, 15, vec![])];
    let database = with_terms(2003);
    let empty = Case {
        title: true,
        frames: 200,
        pixels: Some(90),
        files: images(),
        ..Case::new("nothing-to-load", &database, maps())
    };
    compare_with_original(&Case {
        keys: |frame| match frame {
            // It is grey
            110 => vec![Button::Down],
            115 | 145 | 170 => vec![Button::Decision],
            // The list opens although there is nothing in it
            130 => vec![Button::Shift],
            140 => vec![Button::Up],
            155 => vec![Button::Cancel],
            165 => vec![Button::Up],
            _ => vec![],
        },
        ..empty.clone()
    });
    // In a test play the list is above the new game.
    compare_with_original(&Case {
        options: &["--hide-title", "--test-play"],
        keys: |frame| match frame {
            120 => vec![Button::Decision],
            150 => vec![Button::Cancel],
            _ => vec![],
        },
        ..empty.clone()
    });

    let mut damaged = listed("Hero", 1.0, &[]);
    damaged.truncate(30);
    let files = [
        ("Save02.lsd", damaged),
        ("Save03.lsd", vec![]),
        ("Save04.lsd", b"\x0BLcfSaveDatx".to_vec()),
    ];
    for id in ["1", "2", "3", "4", "100"] {
        let mut case = Case {
            title: false,
            files: images(),
            options: &["--load-game-id", id],
            ..empty.clone()
        };
        case.files.extend(files.clone());
        compare_with_original(&case);
    }
}

/// Windows that are open are not in the file. The event goes on behind them.
#[test]
fn waiting_for_the_player() {
    let key = command(C::KEY_INPUT_PROC, &[9, 1, 1, 1, 0, 0, 0]);
    let mut talk = vec![
        text_command(C::CHANGE_FACE_GRAPHIC, 0, "faces", &[2, 1, 0]),
        message("Hello"),
        line("there\\!, and"),
        count(3),
    ];
    talk.extend(messages::choices(5));
    talk.extend([
        count(3),
        command(C::INPUT_NUMBER, &[3, 5]),
        count(3),
        key.clone(),
        count(3),
        command(C::SHOW_INN, &[0, 10, 0]),
        command(C::STAY, &[]),
        count(4),
        command(C::NO_STAY, &[]),
        count(5),
        command(C::END_INN, &[]),
        wait(5),
    ]);
    for (engine, ldb_id, options) in ENGINES {
        // Newer versions of 2000 have single keys in the command
        let options = match engine {
            "2000" => &["--engine", "rpg2kv150"],
            _ => options,
        };
        let mut database = with_terms(ldb_id);
        database.system.party = vec![1];
        let waiting = [
            key.clone(),
            // Some of the keys, which are never pressed: Shift, left and up of RPG Maker 2000,
            // and with numbers, operators and the time of 2003
            command(C::KEY_INPUT_PROC, &[10, 1, 0, 0, 0, 1, 0, 1, 0, 1]),
            command(
                C::KEY_INPUT_PROC,
                &[11, 1, 0, 0, 1, 1, 1, 12, 1, 1, 0, 1, 0, 1],
            ),
        ];
        database.commonevents = (1..)
            .zip(waiting)
            .map(|(id, key)| {
                let trigger = CommonEvent::TRIGGER_PARALLEL;
                common_event(id, trigger, 0, vec![key, count(6)])
            })
            .collect();
        let script = event(1, 0, 0, P::TRIGGER_AUTO_START, talk.clone());
        let games = save_and_go_on(
            &Case {
                frames: 520,
                pixels: Some(1),
                files: list_of_files()[..9].to_vec(),
                options,
                keys: |frame| match frame % 100 {
                    50 => vec![Button::Down],
                    90 | 96 => vec![Button::Decision],
                    _ => vec![],
                },
                ..Case::new(
                    &format!("save-waiting-{engine}"),
                    &database,
                    vec![mixed_map(20, 15, vec![script])],
                )
            },
            // The message, the choice, the number, the key and the inn
            &[80, 140, 240, 340, 440],
        );
        for game in games {
            assert!(game.variables.get(3) > 0, "{engine}: the event went on");
        }
    }
}

/// Gets on and off, and flies.
#[test]
fn on_board() {
    for (engine, ldb_id, options) in ENGINES {
        let database = with_images(ldb_id);
        let mut tree = start_at(5, 5);
        tree.start.boat_map_id = 1;
        (tree.start.boat_x, tree.start.boat_y) = (7, 6);
        save_and_go_on(
            &Case {
                frames: 330,
                pixels: Some(1),
                files: images(),
                options,
                tree,
                keys: |frame| match frame {
                    55 | 200 | 300 => vec![Button::Decision],
                    90..195 => walk(frame),
                    _ => vec![],
                },
                ..Case::new(
                    &format!("save-on-board-{engine}"),
                    &database,
                    vec![mixed_map(30, 25, vec![person(1, 9, 9, |_| ())])],
                )
            },
            // Up, in the air and down
            &[62, 140, 212],
        );
    }
}

/// A game that is saved with a part of everything, and what is loaded of it
struct Saved {
    name: &'static str,
    database: Database,
    map: lcf::Map,
    file: Save,
}

impl Saved {
    fn case(&self) -> Case<'_> {
        let mut files = images();
        files.extend(picture_files());
        Case {
            frames: 160,
            pixels: Some(1),
            keys: walk,
            files,
            tree: start_at(6, 6),
            ..Case::new(self.name, &self.database, vec![self.map.clone()])
        }
    }

    fn new(name: &'static str, ldb_id: i32) -> Self {
        let party = party_database(ldb_id);
        let mut database = Database {
            actors: party.actors,
            classes: party.classes,
            items: party.items,
            skills: party.skills,
            states: party.states,
            ..with_images(ldb_id)
        };
        database.system.party = vec![1, 2, 3, 4];
        database.animations = vec![drawing_effects::animation(1, "cells")];
        database.commonevents = vec![common_event(
            1,
            CommonEvent::TRIGGER_PARALLEL,
            0,
            vec![wait(2), count(1)],
        )];
        let commands = vec![
            show(
                "small",
                &[1, 0, 50, 50, 0, 100, 0, 1, 100, 100, 100, 100, 1, 5],
            ),
            tint([150, 50, 100, 100], 60),
            command(C::CHANGE_EQUIPMENT, &[1, 1, 0, 0, 1]),
            command(C::CONTROL_SWITCHES, &[0, 3, 3, 0]),
            command(C::TILE_SUBSTITUTION, &[0, 1, 100]),
            command(C::TELEPORT_TARGETS, &[0, 1, 2, 3, 0, 0]),
            command(C::CHANGE_ENCOUNTER_STEPS, &[1000]),
            text_command(C::CHANGE_PBG, 0, "large", &[1, 1, 1, 3, 1, -4]),
            wait(5),
            command(C::SHOW_BATTLE_ANIMATION, &[1, 2, 0, 0]),
            wait(30),
        ];
        let map = mixed_map(
            30,
            25,
            vec![
                looping(1, commands),
                person(2, 8, 8, |page| page.move_type = P::MOVE_TYPE_RANDOM),
                person(3, 9, 5, |page| {
                    let steps = [MoveCommand::MOVE_LEFT, MoveCommand::MOVE_RIGHT];
                    page.move_type = P::MOVE_TYPE_CUSTOM;
                    page.move_route.repeat = true;
                    page.move_route.move_commands = steps.map(move_command).to_vec();
                }),
                event(
                    4,
                    0,
                    0,
                    P::TRIGGER_AUTO_START,
                    vec![wait(5), count(3), wait(5)],
                ),
            ],
        );
        let mut this = Self {
            name,
            database,
            map,
            file: Save::default(),
        };
        let file = save_at(&this.case(), &[70]).remove(0);
        this.file = Save::read(&file, this.encoding()).unwrap();
        this
    }

    fn encoding(&self) -> Encoding {
        Encoding::for_name("1252").unwrap()
    }

    /// The changed file in the same game
    fn play_with(&self, change: impl Fn(&mut Save)) -> Game {
        let mut file = self.file.clone();
        change(&mut file);
        let engine = match self.database.system.ldb_id {
            2003 => lcf::Engine::Rm2k3,
            _ => lcf::Engine::Rm2k,
        };
        compare_with_original(&Case {
            load: Some(file.write(engine, self.encoding()).unwrap()),
            pixels: Some(file.system.frame_count + 1),
            frames: file.system.frame_count + 60,
            ..self.case()
        })
    }
}

/// Files of other programs and versions
#[test]
fn versions() {
    for ldb_id in [2000, 2003] {
        let saved = Saved::new("save-versions", ldb_id);
        for version in [0, 600, 811, 9999, 10000, -1] {
            saved.play_with(|save| {
                save.easyrpg_data.version = version;
                // As old versions wrote it
                save.party_location.base.animation_type = P::ANIM_TYPE_CONTINUOUS;
                save.boat_location.base.animation_type = P::ANIM_TYPE_CONTINUOUS;
                save.boat_location.vehicle = 0;
                // From a move route. It is lost
                save.party_location.base.sprite_name = "$large".into();
            });
        }
    }
}

/// Somebody has saved the map or the database again in the editor.
#[test]
fn edited_files() {
    for ldb_id in [2000, 2003] {
        let mut saved = Saved::new("save-edited", ldb_id);
        saved.play_with(|_| ());
        saved.database.system.save_count = 5;
        saved.play_with(|_| ());
        match ldb_id {
            2000 => saved.map.save_count = 2,
            _ => saved.map.save_count_2k3e = 2,
        }
        saved.play_with(|_| ());
    }
}

/// The game has changed since it was saved, but the numbers that tell this have not: other
/// events, a smaller map and database
#[test]
fn another_version_of_the_game() {
    for ldb_id in [2000, 2003] {
        let mut saved = Saved::new("save-changed-game", ldb_id);
        saved.map = mixed_map(
            20,
            15,
            vec![
                // Number 2 has gone, 3 has two pages and another place, 4 is new
                looping(1, vec![wait(1), count(2)]),
                {
                    let mut event = person(3, 1, 1, |_| ());
                    event.pages.push(event.pages[0].clone());
                    event.pages[1].character_name = "$large".into();
                    event
                },
                person(4, 12, 9, |page| page.move_type = P::MOVE_TYPE_TOWARD),
            ],
        );
        saved.map.chipset_id = 2;
        let database = &mut saved.database;
        database.actors.truncate(1);
        database.commonevents.clear();
        database.animations.clear();
        database.chipsets.truncate(2);
        database.items.clear();
        database.switches.truncate(1);
        database.variables.truncate(1);
        let game = saved.play_with(|save| {
            // Outside of the map now
            save.party_location.base.position_x = 25;
        });
        assert!(game.map.events.iter().any(|event| event.data.id == 4));
    }
}

/// Numbers that no program writes, each in a file of its own
#[test]
fn damaged_numbers() {
    type Change = fn(&mut Save);
    let all: [Change; 13] = [
        |save| save.party_location.base.position_x = -1000,
        |save| save.party_location.base.position_y = i32::MAX,
        |save| save.party_location.base.direction = 200,
        |save| save.party_location.base.remaining_step = -5,
        |save| save.system.frame_count = i32::MAX - 2000,
        // An event that a command has destroyed
        |save| drop(save.map_info.events.remove(1)),
        |save| save.screen.tint_time_left = -1,
        |save| {
            save.screen.battleanim_active = true;
            save.screen.battleanim_id = 77;
        },
        |save| {
            save.inventory.party = vec![7, -1, 2, 2, 3, 1];
            save.inventory.item_ids = vec![5, 5, -2];
            save.inventory.gold = -7;
        },
        |save| {
            for actor in &mut save.actors {
                actor.level = 500;
                actor.exp = -1;
                actor.current_hp = 1 << 30;
                actor.equipped = vec![3, 3, -9, 1000, 5, 5, 5];
                actor.skills = vec![-1, 90, 90, 1, 91, 92, 2];
            }
            save.actors[1].level = -5;
        },
        |save| {
            for actor in &mut save.actors {
                actor.status = vec![4; 300];
            }
        },
        |save| {
            for event in &mut save.map_info.events {
                event.base.move_route_index = -9;
                event.original_move_route_index = 99;
                event.base.sprite_id = 9;
                event.base.move_speed = 99;
                event.base.layer = 7;
                event.base.anim_frame = -2;
            }
        },
        |save| {
            for event in &mut save.map_info.events {
                let state = &mut event.parallel_event_execstate;
                // Keys of the other engine
                (state.keyinput_2kright, state.keyinput_2k3right) = (1, 1);
                for frame in &mut state.stack {
                    frame.current_command = 1_000_000;
                    frame.event_id = -4;
                    frame.subcommand_path = vec![255; 3];
                }
            }
        },
    ];
    let saved = [2000, 2003].map(|ldb_id| Saved::new("save-damaged", ldb_id));
    for (change, saved) in all.into_iter().zip(saved.iter().cycle()) {
        saved.play_with(change);
    }
}

/// Texts are in the code page of the game, also in the name of a hero that an event has set.
#[test]
fn japanese_texts() {
    let mut database = with_terms(2000);
    database.system.party = vec![1];
    database.actors[0].name = "アレックス".into();
    database.terms.file = "ファイル".into();
    let script = event(
        1,
        0,
        0,
        P::TRIGGER_AUTO_START,
        vec![
            text_command(C::CHANGE_HERO_NAME, 0, "勇者", &[1]),
            text_command(C::PLAY_BGM, 0, "音楽", &[0, 100, 100, 50]),
            wait(10),
            command(C::OPEN_SAVE_MENU, &[]),
            command(C::OPEN_SAVE_MENU, &[]),
            command(C::ERASE_EVENT, &[]),
        ],
    );
    let game = compare_with_original(&Case {
        frames: 260,
        pixels: Some(1),
        encoding: "932",
        keys: |frame| match frame {
            110 => vec![Button::Decision],
            // Shows what was saved
            200 => vec![Button::Cancel],
            _ => vec![],
        },
        ..Case::new(
            "save-japanese",
            &database,
            vec![mixed_map(20, 15, vec![script])],
        )
    });
    assert_eq!(game.system.data.save_count, 1);
}

/// Nothing can be written where a folder is.
#[test]
fn saving_fails() {
    let database = with_terms(2003);
    let script = event(
        1,
        0,
        0,
        P::TRIGGER_AUTO_START,
        vec![
            command(C::OPEN_SAVE_MENU, &[]),
            count(1),
            command(C::ERASE_EVENT, &[]),
        ],
    );
    let mut files = images();
    files.push(("Save01.lsd/x", vec![]));
    let game = compare_with_original(&Case {
        frames: 100,
        pixels: Some(1),
        files,
        keys: |frame| match frame {
            40 => vec![Button::Decision],
            _ => vec![],
        },
        ..Case::new(
            "save-fails",
            &database,
            vec![mixed_map(20, 15, vec![script])],
        )
    });
    assert_eq!(game.system.data.save_count, 0);
    assert_eq!(game.variables.get(1), 1, "the event went on");
}
