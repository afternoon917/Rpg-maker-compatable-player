//! The Maniac patch and the commands of EasyRPG on the map: information, saved games, keys,
//! copies of events, routes and the place of the screen.

use super::super::game::Game;
use super::super::map_data::*;
use super::drawing_effects::picture_files;
use super::drawing_map::{images, mixed_map, person, script, start_at, walk, with_images};
use super::*;
use crate::engine::global_save;
use crate::engine::scene::SceneKind;
use EventCommand as C;
use EventPage as P;

const MANIAC: &[&str] = &["--patch-maniac"];
const EASYRPG: &[&str] = &["--patch-easyrpg"];
const BOTH: &[&str] = &["--patch-maniac", "--patch-easyrpg"];

/// Party of one actor with a face
fn database() -> Database {
    let mut database = with_images(2003);
    database.system.party = vec![1];
    database.system.ship_name = "people".into();
    database.system.ship_index = 5;
    let actor = &mut database.actors[0];
    actor.name = "Hero".into();
    actor.face_name = "faces".into();
    actor.face_index = 5;
    database
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let mut files = images();
    let faces = (picture_files().into_iter())
        .find(|(name, _)| name.ends_with("large.png"))
        .unwrap();
    files.push(("FaceSet/faces.png", faces.1));
    files
}

fn case<'a>(name: &'a str, database: &'a Database, events: Vec<Event>) -> Case<'a> {
    Case {
        options: MANIAC,
        files: files(),
        tree: start_at(6, 5),
        pixels: Some(2),
        ..Case::new(name, database, vec![mixed_map(25, 20, events)])
    }
}

/// Commands that begin anew after the last one
fn looping(id: i32, commands: Vec<EventCommand>) -> Event {
    event(id, id, 0, P::TRIGGER_PARALLEL, commands)
}

fn variables(game: &Game, ids: std::ops::Range<i32>) -> Vec<i32> {
    ids.map(|id| game.variables.get(id)).collect()
}

/// Everything about the map, the calls, faces, sprites, music and the place of the screen
#[test]
fn game_info() {
    let info = |parameters: &[i32]| {
        let mut parameters = parameters.to_vec();
        parameters.resize(8, 0);
        command(C::MANIAC_GET_GAME_INFO, &parameters)
    };
    let stack = |base| {
        // Below 0 the original reads what is behind the stack.
        let states = (0..5).map(|peek| info(&[0, 4, base + 5 * peek, 0, peek]));
        states.collect::<Vec<_>>()
    };
    let mut database = database();
    database.commonevents = vec![
        common_event(1, CommonEvent::TRIGGER_CALL, 0, stack(100)),
        common_event(2, CommonEvent::TRIGGER_PARALLEL, 0, stack(140)),
    ];
    let mut commands = vec![
        info(&[0, 0, 10]),
        // Around the map and inside of it
        info(&[0, 1, 0, -2, -1, 7, 5, 20]),
        info(&[0, 1, 1, 20, 16, 7, 5, 60]),
        set_variable(1, 3),
        set_variable(2, 4),
        info(&[0x1111, 1, 0, 1, 2, 1, 2, 180]),
        info(&[0, 1, 0, 1, 1, 0, 5, 20]),
        info(&[0, 1, 0, 1, 1, 5, -1, 20]),
        info(&[0, 2, 12]),
        info(&[0, 5, 14]),
        // Faces: of the message, of actors
        info(&[0, 6, 1, 200, 1]),
        text_command(C::CHANGE_FACE_GRAPHIC, 0, "faces", &[3, 0, 0]),
        info(&[0, 6, 2, 201, 1]),
        text_command(C::CHANGE_ACTOR_FACE, 0, "other", &[1, 7]),
        info(&[0, 6, 3, 202, 0, 1, 0]),
        info(&[0, 6, 4, 203, 0, 1, 1]),
        info(&[0, 6, 5, 204, 0, 99, 1]),
        // Sprites
        text_command(C::CHANGE_SPRITE_ASSOCIATION, 0, "$large", &[1, 2, 0]),
        info(&[0, 7, 6, 205, 0, 1, 0]),
        info(&[0, 7, 7, 206, 0, 1, 1]),
        info(&[0, 7, 8, 207, 0, 99, 0]),
        info(&[0, 7, 8, 207, 0, 2, 0]),
    ];
    let numbers = [10001, 10002, 10003, 10004, 10005, 2, 3, 77];
    for (index, number) in (0..).zip(numbers) {
        for dynamic in 0..2 {
            let to = 210 + 2 * index + dynamic;
            commands.push(info(&[0, 7, to, to, 1, number, dynamic]));
        }
    }
    commands.extend([
        command(C::CALL_EVENT, &[0, 1, 0]),
        text_command(C::PLAY_BGM, 0, "song", &[100, 70, 110, 20]),
        info(&[0, 10, 9, 240]),
        command(C::SHAKE_SCREEN, &[3, 6, 30, 0]),
        command(C::PAN_SCREEN, &[2, 1, 6, 3, 0]),
        command(C::LOOP, &[]),
        text_command(C::MANIAC_GET_GAME_INFO, 1, "", &[0, 8, 15, 0, 0, 0, 0, 0]),
        text_command(C::MANIAC_GET_GAME_INFO, 1, "", &[0, 9, 17, 0, 0, 0, 0, 0]),
        text_command(C::WAIT, 1, "", &[0]),
        command(C::END_LOOP, &[]),
    ]);
    // Another sprite than that of the page
    let sprite = |id| {
        let name = b"people".map(i32::from);
        let route = [&[id, 8, 0, 0, 34, 6][..], &name, &[2]];
        command(C::MOVE_EVENT, &route.concat())
    };
    let mut events = vec![
        looping(1, commands),
        person(2, 9, 9, |_| {}),
        person(3, 12, 9, |page| page.condition.flags.switch_a = true),
        script(4, vec![sprite(2), sprite(10001)]),
    ];
    events[2].pages[0].condition.switch_a_id = 5;
    let game = compare_with_original(&Case {
        frames: 160,
        keys: walk,
        ..case("game_info", &database, events)
    });
    assert_eq!(variables(&game, 10..15), [25, 20, 320, 240, 1]);
    assert_eq!(variables(&game, 240..244), [100, 70, 110, 20]);
    assert_eq!(game.strings.values[&4], "other");
    assert_eq!(game.strings.values[&7], "$large");
}

/// Saves and loads without a menu, also from another map. The values of all saved games tell
/// how often.
#[test]
fn saving_and_loading() {
    let global = |operation, kind, here, there| {
        command(
            C::MANIAC_CONTROL_GLOBAL_SAVE,
            &[operation, 0, kind, here, there, 1],
        )
    };
    let info = |slot, faces: [i32; 5]| {
        let start = [0, slot, 30, 31, 32, 33, 0];
        command(C::MANIAC_GET_SAVE_INFO, &[&start[..], &faces].concat())
    };
    // Variable 1 is the number of times that a game was loaded
    let less_than = |number, commands: Vec<EventCommand>| {
        let indented = commands.into_iter().map(|command| EventCommand {
            indent: 1,
            ..command
        });
        let mut all = vec![command(C::CONDITIONAL_BRANCH, &[1, 1, 0, number, 4, 0])];
        all.extend(indented);
        all.push(command(C::END_BRANCH, &[]));
        all
    };
    let commands = [
        vec![
            command(C::MANIAC_SAVE, &[0, 0, 1, 20]),
            command(C::MANIAC_SAVE, &[0, -1, 1, 20]),
            command(C::MANIAC_SAVE, &[0, 2, 1, 20]),
            // What is behind it runs one frame later, the variable is in the file already
            count(3),
            info(2, [0, 1, 2, 3, 4]),
            info(3, [0, 1, 0, 0, 0]),
            info(0, [0, 1, 0, 0, 0]),
            wait(5),
            command(C::MANIAC_LOAD, &[0, 9]),
            command(C::MANIAC_LOAD, &[0, 0]),
            command(C::MANIAC_LOAD, &[0, 4]),
            command(C::MANIAC_END_LOAD_PROCESS, &[]),
            set_variable(5, 2),
            command(C::MANIAC_SAVE, &[1, 5, 0, 0]),
            count(4),
            // It goes on here after loading too
            global(4, 1, 1, 7),
        ],
        less_than(
            3,
            vec![
                count(1),
                global(5, 1, 1, 7),
                command(C::MANIAC_CONTROL_GLOBAL_SAVE, &[3, 0, 0, 0, 0, 0]),
                command(C::TELEPORT, &[2, 3, 4, 0]),
                wait(3),
                command(C::MANIAC_LOAD, &[1, 5]),
                count(6),
                wait(3),
            ],
        ),
        vec![
            command(C::OPEN_SAVE_MENU, &[0]),
            wait(2),
            command(C::ERASE_EVENT, &[]),
        ],
    ]
    .concat();
    let database = database();
    let moving = person(3, 9, 9, |page| page.move_type = P::MOVE_TYPE_RANDOM);
    let events = vec![
        event(1, 1, 1, P::TRIGGER_AUTO_START, commands.clone()),
        moving,
    ];
    let broken = files()
        .into_iter()
        .chain([("Save04.lsd", b"broken".to_vec())]);
    let start = case("saving_and_loading", &database, events);
    let mut other = start.maps[0].clone();
    other.width = 20;
    other.height = 25;
    let game = compare_with_original(&Case {
        maps: vec![start.maps[0].clone(), other.clone()],
        files: broken.collect(),
        frames: 500,
        keys: taps,
        ..start.clone()
    });
    assert_eq!(game.variables.get(1), 3, "the game was loaded");
    assert_eq!(game.variables.get(6), 0);

    // The same from a common event, which goes on behind the command
    let mut database = database.clone();
    database.commonevents = vec![common_event(1, CommonEvent::TRIGGER_PARALLEL, 0, commands)];
    let game = compare_with_original(&Case {
        name: "saving_and_loading_parallel",
        database: &database,
        maps: vec![mixed_map(25, 20, vec![person(3, 9, 9, |_| {})]), other],
        frames: 700,
        ..start
    });
    // It loads itself again and again, with the variables of the first time on the second map
    assert_eq!((game.map_id(), game.variables.get(1)), (2, 1));
}

/// Colors of what was on the screen in the last frame
#[test]
fn pixels_of_the_screen() {
    let pixels = |modes, flags, [x, y, width, height]: [i32; 4], first| {
        command(
            C::MANIAC_GET_GAME_INFO,
            &[modes, 3, flags, x, y, width, height, first],
        )
    };
    let commands = vec![
        set_variable(1, 100),
        set_variable(2, 90),
        pixels(0, 0, [10, 20, 8, 6], 100),
        pixels(0, 1, [310, 230, 20, 20], 200),
        pixels(0x0011, 0, [1, 2, 5, 5], 700),
        pixels(0, 0, [-3, -3, 6, 6], 800),
        pixels(0, 0, [0, 0, 0, 4], 900),
        pixels(0, 0, [400, 0, 2, 2], 910),
        wait(0),
    ];
    let database = database();
    let game = compare_with_original(&Case {
        frames: 220,
        keys: walk,
        ..case("screen_pixels", &database, vec![looping(1, commands)])
    });
    assert_ne!(variables(&game, 100..148), [0; 48]);
}

/// Values for all saved games: lists of them, a file that is there already, one that is damaged
#[test]
fn values_of_all_saved_games() {
    let values = |operation, modes, kind, here, there, count| {
        command(
            C::MANIAC_CONTROL_GLOBAL_SAVE,
            &[operation, modes, kind, here, there, count],
        )
    };
    let simple = |operation| values(operation, 0, 0, 0, 0, 0);
    let commands = vec![
        values(4, 0, 1, 1, 1, 5),
        values(4, 0, 0, 1, 1, 5),
        command(C::CONTROL_VARS, &[1, 11, 30, 0, 3, 1, 1000]),
        command(C::CONTROL_SWITCHES, &[1, 12, 18, 0]),
        set_variable(6, 20),
        set_variable(7, 9),
        set_variable(8, 4),
        values(5, 0, 1, 11, 11, 10),
        values(5, 0x111, 1, 6, 7, 8),
        values(5, 0, 0, 10, 2, 9),
        values(5, 0, 2, 10, 2, 9),
        values(5, 0, 1, 10, 2, -1),
        simple(2),
        values(5, 0, 1, 12, 40, 1),
        // Not saved, the file is read again
        simple(1),
        values(4, 0, 1, 50, 1, 45),
        simple(3),
        simple(3),
        simple(0),
        values(4, 0, 0, 50, 1, 45),
        simple(9),
        values(4, 0, 1, -3, -3, 8),
        // This one is saved when the program ends
        values(5, 0, 1, 12, 41, 1),
    ];
    let mut save = game(vec![]).global_save;
    save.variables.op(3, crate::engine::variables::Op::Set, 77);
    save.switches.set(2, true);
    let file = save.write(crate::text::Encoding::for_name("1252").unwrap());
    let cut = file[..file.len() - 3].to_vec();
    let mut other_header = file.clone();
    other_header[4] = b'X';
    let saves = [
        None,
        Some(file),
        Some(cut),
        Some(other_header),
        Some(vec![]),
        Some(vec![11]),
    ];
    for (number, save) in saves.into_iter().enumerate() {
        let mut files = files();
        files.extend(save.map(|save| (global_save::FILE_NAME, save)));
        let name = format!("global_save_{number}");
        let database = database();
        let game = compare_with_original(&Case {
            files,
            frames: 20,
            pixels: None,
            ..case(&name, &database, vec![script(1, commands.clone())])
        });
        assert_eq!(variables(&game, 62..66), variables(&game, 13..17));
        assert_ne!(variables(&game, 62..66), [0; 4]);
        // Of the cut file, only zeros are missing
        let is_read = [1, 2].contains(&number);
        assert_eq!(game.variables.get(3), if is_read { 77 } else { 0 });
    }
}

/// All keys at once, each alone, and the mouse
#[test]
fn keys_and_the_mouse() {
    let commands = vec![
        command(C::MANIAC_KEY_INPUT_PROC_EX, &[0, 10, 0, 0]),
        command(C::MANIAC_KEY_INPUT_PROC_EX, &[1, 60, 0, 0]),
        command(C::MANIAC_KEY_INPUT_PROC_EX, &[2, 1, 1, 2]),
        // Which of the numbers of Windows are pressed: their sum
        command(C::CONTROL_VARS, &[0, 1, 1, 3, 1, 2, 0]),
        command(C::CONTROL_VARS, &[0, 3, 3, 1, 1, 1, 0]),
        count(2),
        command(C::MANIAC_KEY_INPUT_PROC_EX, &[2, 4, 0, 0x26]),
        command(C::MANIAC_KEY_INPUT_PROC_EX, &[3, 5, 0, 0]),
        command(C::MANIAC_GET_MOUSE_POSITION, &[6, 7]),
        command(C::MANIAC_SET_MOUSE_POSITION, &[0, 5, 5]),
        // The mouse and keys together
        command(
            C::KEY_INPUT_PROC,
            &[8, 0, 0, 3, 3, 1, 1, 0, 0, 3, 3, 1, 1, 3],
        ),
        wait(0),
    ];
    // Each of them as long as the event needs to ask for all numbers
    let raw_input = "\
        100 5,7 A B Z 0 9\n\
        690 -3,400 SHIFT RCTRL LALT SPACE RETURN\n\
        1210 319,239 LSHIFT CTRL RALT LEFT UP\n\
        1730 12,13 KP_0 KP_9 F1 F12 BACKSPACE\n\
        2250 100,100\n\
        2260 0,0 RIGHT DOWN\n";
    let names = raw_input.split_ascii_whitespace();
    let known = names.filter(|name| crate::engine::keys::Key::by_name(name).is_some());
    assert!(known.count() > 15);
    let database = database();
    let game = compare_with_original(&Case {
        raw_input,
        frames: 2400,
        keys: walk,
        // The reference has no keyboard and warns on the screen
        pixels: None,
        ..case("keys", &database, vec![looping(1, commands)])
    });
    let [asked, pressed] = [2, 3].map(|id| game.variables.get(id));
    assert!(asked > 1000 && pressed > 10, "{asked} {pressed}");
}

/// The mouse moves in every frame. The first one of a scene still has the place before it.
#[test]
fn mouse_in_the_first_frame() {
    let mouse = |first| command(C::MANIAC_GET_MOUSE_POSITION, &[first, first + 1]);
    let commands = vec![
        mouse(1),
        wait(0),
        mouse(3),
        command(C::OPEN_MAIN_MENU, &[]),
        mouse(5),
        wait(1),
        mouse(7),
        command(C::MANIAC_SAVE, &[0, 0, 1, 0, 0]),
        wait(0),
        mouse(9),
    ];
    let raw_input: String = (1..600)
        .map(|frame| format!("{frame} {frame},{}\n", 1000 - frame))
        .collect();
    let database = database();
    let game = compare_with_original(&Case {
        raw_input: &raw_input,
        frames: 400,
        keys: taps,
        ..case("mouse", &database, vec![script(1, commands)])
    });
    let place = |id| game.variables.get(id) + game.variables.get(id + 1);
    assert_eq!([1, 3].map(place), [1000; 2]);
}

/// Tiles of the map are changed while it is shown: single ones, areas, lists in variables.
#[test]
fn other_tiles() {
    let tiles = |modes, is_list, layer, [tile, x, y, width, height]: [i32; 5], alone| {
        command(
            C::MANIAC_REWRITE_MAP,
            &[modes, is_list, layer, tile, x, y, width, height, alone],
        )
    };
    let block_d = 18;
    let mut commands = vec![
        wait(1),
        // Water, ground and other tiles with their neighbors
        tiles(0, 0, 0, [0, 2, 2, 4, 3], 0),
        tiles(0, 0, 0, [1, 5, 3, 4, 3], 0),
        tiles(0, 0, 0, [2, 8, 1, 3, 6], 0),
        wait(1),
        tiles(0, 0, 0, [block_d, 11, 2, 5, 5], 0),
        tiles(0, 0, 0, [block_d, 13, 4, 1, 1], 1),
        tiles(0, 0, 0, [block_d + 4, 12, 5, 6, 4], 0),
        tiles(0, 0, 0, [50, 13, 6, 2, 1], 0),
        wait(1),
        tiles(0, 0, 0, [-1, -2, -2, 5, 5], 0),
        tiles(0, 0, 0, [4000, 0, 9, 3, 3], 0),
        tiles(0, 0, 1, [7, 3, 8, 6, 2], 0),
        tiles(0, 0, 1, [0, 4, 8, 1, 2], 0),
        tiles(0, 0, 1, [-7, 5, 9, 1, 1], 0),
        tiles(0, 0, 1, [900, 5, 9, 1, 1], 0),
        wait(1),
        command(C::CONTROL_VARS, &[1, 20, 99, 0, 3, 0, 160]),
        tiles(0, 1, 0, [20, 15, 9, 8, 8], 0),
        tiles(0, 1, 1, [21, 1, 11, 6, 6], 0),
        set_variable(1, 12),
        set_variable(2, 11),
        tiles(0x01110, 0, 0, [1, 1, 2, 2, 2], 1),
        tiles(0, 0, 0, [3, 20, 15, 100, 100], 0),
        wait(1),
        command(C::CHANGE_MAP_TILESET, &[2]),
        wait(1),
        // The tiles are new, the map keeps what was changed
        tiles(0, 0, 0, [0, 9, 9, 3, 3], 0),
    ];
    commands.extend((0..16).flat_map(|number| {
        let (x, y) = (number % 4 * 2, number / 4 * 2);
        [
            tiles(0, 0, 0, [number % 3, x + 5, y + 5, 1, 1], 0),
            tiles(0, 0, 0, [block_d + number % 12, x + 14, y + 6, 1, 2], 0),
        ]
    }));
    let database = database();
    for (name, options) in [("other_tiles", MANIAC), ("other_tiles_without", EASYRPG)] {
        compare_with_original(&Case {
            options,
            frames: 60,
            ..case(name, &database, vec![script(1, commands.clone())])
        });
    }
}

/// Options that a game can set. Not all of them do something.
#[test]
fn game_options() {
    let option = |modes, kind, first, second| {
        command(C::MANIAC_SET_GAME_OPTION, &[modes, kind, first, second])
    };
    let commands = vec![
        set_variable(1, 5),
        option(0, 0, 1, 0),
        option(0, 0, 0, 0),
        option(0, 1, 60, 18),
        option(0, 1, -5, 0),
        option(0, 2, 100, 0),
        option(0, 3, 0, 0),
        option(0, 4, 1, 0),
        option(0, 5, 2, 0),
        option(0, 6, 2, 0),
        option(0, 7, 48, 64),
        option(1, 7, 1, 7),
        option(0, 8, 0, 0),
    ];
    let database = database();
    let game = compare_with_original(&Case {
        frames: 30,
        ..case("game_options", &database, vec![script(1, commands)])
    });
    assert_eq!(game.system.data.maniac_battle_origin, 2);
    assert_eq!(game.system.data.maniac_message_face_width, 5);
    assert!(game.env.debug_flag);
}

/// The map asks for the keys of the debug mode twice in a frame that loads a saved game.
#[test]
fn two_debug_menus() {
    // The game loads itself again and again, in this frame of the saved game
    const LOADS: i32 = 12;
    let commands = vec![
        command(C::MANIAC_SET_GAME_OPTION, &[0, 1, 0, 2]),
        wait(1),
        command(C::MANIAC_SAVE, &[0, 1, 0, 0]),
        wait(1),
        command(C::MANIAC_LOAD, &[0, 1]),
    ];
    let database = database();
    type Keys = fn(i32) -> Vec<Button>;
    fn keys(frame: i32, opens: Button) -> Vec<Button> {
        match frame {
            LOADS => vec![opens],
            40 => vec![Button::Cancel],
            _ => vec![],
        }
    }
    let cases: [(Keys, _); 2] = [
        (|frame| keys(frame, Button::DebugMenu), SceneKind::Debug),
        (|frame| keys(frame, Button::DebugSave), SceneKind::Save),
    ];
    for (keys, scene) in cases {
        let game = compare_with_original(&Case {
            frames: 60,
            keys,
            ..case(
                "two-debug-menus",
                &database,
                vec![script(1, commands.clone())],
            )
        });
        // One is closed, the other is still there
        assert_eq!(game.scenes.shown, scene);
    }
}

/// Frames of the game and pictures in a second, with messages on the screen that go after some time
#[test]
fn speed_of_the_game() {
    let option = |kind, value| command(C::MANIAC_SET_GAME_OPTION, &[0, kind, value, 0]);
    let speeds = [120, 500, 10, 25, 9000, 1, 61, 60];
    let commands = speeds.into_iter().zip(0..).flat_map(|(fps, number)| {
        let frames = fps.clamp(10, 200) / 10;
        [
            wait(1),
            option(8, 0),
            option(1, fps),
            wait(frames / 6),
            option(3, number % 4),
            wait(frames / 6),
        ]
    });
    let commands = commands.chain([option(3, 0), wait(80)]).collect();
    let events = vec![
        script(1, commands),
        person(3, 9, 9, |page| page.move_type = P::MOVE_TYPE_RANDOM),
    ];
    let database = database();
    let game = compare_with_original(&Case {
        frames: 1500,
        keys: walk,
        ..case("speed_of_the_game", &database, events)
    });
    assert_eq!(game.system.options.target_fps, 60);
}

/// Copies of events from this and another map, also in saved games, and events that are gone
#[test]
fn copies_of_events() {
    let copy = |map, event, x, y, target, name| {
        let values = [0, map, 0, event, 0, x, 0, y, 0, target];
        text_command(C::EASYRPG_CLONE_MAP_EVENT, 0, name, &values)
    };
    let destroy = |id| command(C::EASYRPG_DESTROY_MAP_EVENT, &[0, id]);
    let moving = |id, x, y| {
        let mut event = person(id, x, y, |page| {
            page.move_type = P::MOVE_TYPE_RANDOM;
            page.trigger = P::TRIGGER_PARALLEL;
            page.event_commands = vec![count(20 + id), wait(3)];
        });
        event.name = format!("Event {id}");
        event
    };
    let commands = vec![
        wait(2),
        copy(0, 3, 10, 5, 0, ""),
        wait(1),
        copy(0, 3, 11, 5, 40, "Copy"),
        copy(0, 4, 12, 5, 30, "Copy of a copy"),
        copy(0, 30, 13, 5, 0, ""),
        // Over one that is there, itself, and one that does not exist
        copy(0, 5, 2, 9, 4, ""),
        copy(0, 99, 1, 1, 0, ""),
        copy(1, 3, -5, 70, 50, ""),
        wait(3),
        // From another map
        copy(2, 1, 3, 11, 0, ""),
        copy(2, 2, 4, 11, 2, "Two"),
        command(C::MOVE_EVENT, &[40, 8, 1, 0, MoveCommand::MOVE_RIGHT]),
        command(C::SHOW_BATTLE_ANIMATION, &[1, 40, 0, 0]),
        wait(5),
        destroy(40),
        destroy(99),
        wait(4),
        copy(0, 5, 15, 5, 0, ""),
        destroy(5),
        wait(10),
        count(1),
        destroy(0),
        count(2),
        wait(1),
        count(3),
    ];
    let mut database = database();
    let last = vec![
        wait(40),
        destroy(10005),
        count(4),
        destroy(51),
        copy(0, 3, 7, 7, 0, ""),
    ];
    database.commonevents = vec![common_event(1, CommonEvent::TRIGGER_PARALLEL, 0, last)];
    let events = vec![
        looping(1, commands),
        moving(3, 5, 9),
        moving(5, 8, 9),
        moving(4, 7, 12),
    ];
    let other = map_with(vec![moving(1, 1, 1), moving(2, 2, 2)]);
    let start = case("copies", &database, events);
    let case = Case {
        options: BOTH,
        maps: vec![start.maps[0].clone(), other],
        frames: 420,
        keys: walk,
        ..start
    };
    let game = compare_with_original(&case);
    assert_eq!(game.variables.get(1), 1);
    assert!(game.event_index(50).is_some());
    assert!(game.event_index(40).is_none());
    save_and_go_on(&case, &[70, 100, 200, 300]);

    // Without the patch the commands do nothing
    let game = compare_with_original(&Case {
        name: "copies_without",
        options: &[],
        ..case
    });
    assert!(game.event_index(50).is_none());
}

/// A map with walls at random places, the same for each `variant`
fn labyrinth(variant: i32, events: Vec<Event>) -> lcf::Map {
    let mut map = map_with(events);
    let mut number: u32 = 77 + variant as u32;
    for tile in &mut map.lower_layer {
        number = number.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        if number >> 16 & 7 < 2 {
            *tile = (BLOCK_E + 1) as i16;
        }
    }
    map
}

/// Routes through a labyrinth, around events, with all options, on maps that begin anew at
/// their edges
#[test]
fn routes_around_obstacles() {
    let route = |event, x, y, search, steps, flags, rest: &[i32]| {
        let first = [0, event, 0, x, 0, y, 0, search, 0, steps, flags];
        command(C::EASYRPG_PATHFINDER, &[&first[..], rest].concat())
    };
    let waiting = |event, limit, var| {
        command(
            C::EASYRPG_WAIT_FOR_SINGLE_MOVEMENT,
            &[0, event, 0, limit, 0, var],
        )
    };
    const ALL: i32 = i32::MAX;
    let commands = vec![
        set_variable(10, 2),
        set_variable(11, 4),
        set_variable(12, 5),
        // Where it is already
        route(3, 5, 5, ALL, -1, 0, &[0, 0, 0, 8]),
        waiting(3, 0, 30),
        route(3, 15, 12, ALL, -1, 0, &[0, 0, 0, 8]),
        waiting(3, 0, 31),
        route(4, 1, 1, ALL, -1, 2, &[0, 0, 0, 8]),
        route(4, 12, 1, ALL, 5, 1, &[0, 2, 3, 5, 0, 7]),
        waiting(4, 3, 32),
        route(5, 18, 13, 60, -1, 2 | 8, &[0, 0]),
        wait(1),
        route(5, 0, 0, ALL, 4, 2 | 8, &[0, 0]),
        waiting(5, 5, 33),
        // The others are no obstacles: a list in variables
        route(10001, 9, 9, ALL, -1, 16, &[1, 0, 10, 1, 8]),
        route(10001, 9, 9, ALL, -1, 16, &[0, 0, 0, 7]),
        waiting(10001, 2, 34),
        waiting(99, 0, 35),
        route(99, 0, 0, ALL, -1, 0, &[0, 0]),
        route(3, 30, 30, 0, -1, 0, &[0, 0]),
        route(3, 30, 30, ALL, 0, 0, &[0, 0]),
        route(3, 30, 30, ALL, -7, 0, &[0, 0]),
        route(3, 30, 30, ALL, -1, 2, &[0, 0, 0, 8]),
        waiting(3, 2, 36),
        route(10002, 6, 6, ALL, -1, 0, &[0, 0, 0, 8]),
        count(1),
    ];
    let database = testing_database();
    let mut found = 0;
    for variant in 0..12 {
        let events = vec![
            looping(1, commands.clone()),
            event(3, 5, 5, P::TRIGGER_ACTION, vec![]),
            event(4, 11, 10, P::TRIGGER_ACTION, vec![]),
            event(5, 10, 3, P::TRIGGER_ACTION, vec![]),
            event(6, 1, 1, P::TRIGGER_ACTION, vec![]),
        ];
        let mut map = labyrinth(variant, events);
        map.scroll_type = variant % 4;
        let name = format!("routes_{variant}");
        let game = compare_with_original(&Case {
            options: if variant % 2 == 0 { EASYRPG } else { BOTH },
            frames: 1500,
            ..Case::new(&name, &database, vec![map])
        });
        found += game.variables.get(1);
    }
    assert!(found > 0, "the events come to the end of their commands");
}

fn testing_database() -> Database {
    crate::engine::testing::database()
}

/// Events that another event starts by their place
#[test]
fn events_are_started_by_others() {
    let start = |parameters: &[i32]| command(C::EASYRPG_TRIGGER_EVENT_AT, parameters);
    let told = vec![
        count(1),
        command(C::CONDITIONAL_BRANCH, &[8, 0, 0, 0, 0, 0]),
    ]
    .into_iter()
    .chain([count_in(1, 2), command(C::END_BRANCH, &[]), wait(2)]);
    let told: Vec<_> = told.collect();
    let commands = vec![
        set_variable(5, 7),
        start(&[0, 7, 0, 8]),
        wait(2),
        start(&[1, 5, 0, 8, 0]),
        wait(2),
        start(&[0, 7, 0, 8, 1]),
        start(&[0, 9, 0, 9, 1]),
        start(&[0, 10, 0, 9, 1]),
        wait(6),
    ];
    let below = person(5, 9, 9, |page| {
        page.layer = P::LAYERS_BELOW;
        page.event_commands = vec![count(3)];
    });
    let touched = person(6, 10, 9, |page| {
        page.trigger = P::TRIGGER_TOUCHED;
        page.event_commands = vec![count(4)];
    });
    let events = vec![
        looping(1, commands.clone()),
        event(2, 4, 4, P::TRIGGER_ACTION, commands),
        person(3, 7, 8, |page| page.event_commands = told.clone()),
        person(4, 7, 8, |page| page.event_commands = vec![count(6)]),
        below,
        touched,
    ];
    let database = database();
    let game = compare_with_original(&Case {
        options: EASYRPG,
        frames: 300,
        ..case("started_events", &database, events)
    });
    assert!(game.variables.get(1) > 2 && game.variables.get(6) > 2);
    assert_eq!(variables(&game, 3..5), [0, 0]);
}

/// The map is moved by pixels, in all ways, with saved games in between.
#[test]
fn panning_by_pixels() {
    let pan = |operation, modes, x, y, flags, speed| {
        command(C::PAN_SCREEN, &[operation, modes, x, y, flags, speed])
    };
    let commands = vec![
        set_variable(1, 33),
        set_variable(2, -21),
        pan(4, 0, 50, 20, 1, 1500),
        wait(1),
        pan(5, 0, -50, 17, 1, 30),
        pan(4, 0x111, 1, 2, 1, 1),
        pan(5, 0, 3, 4, 0, 40),
        wait(2),
        pan(6, 0, 100, 90, 1, 5000),
        pan(7, 0, 100, 90, 1, 20),
        pan(6, 0, 120, 60, 3, 2300),
        pan(7, 0, 120, 60, 3, 25),
        pan(6, 0, 160, 120, 5, 1200),
        pan(7, 0, 130, 140, 7, 33),
        pan(4, 0, 9, 9, 1, 0),
        pan(6, 0, 10, 10, 1, 0),
        // The old ways in between
        command(C::PAN_SCREEN, &[2, 1, 4, 3, 1]),
        pan(4, 0, 7, 0, 0, 700),
        command(C::PAN_SCREEN, &[3, 0, 0, 5, 1]),
        // Without the last parameter nothing happens
        command(C::PAN_SCREEN, &[4, 0, 50, 20, 1]),
        pan(8, 0, 50, 20, 1, 5),
        pan(5, 0, 1000, 1000, 1, 50),
        command(C::PAN_SCREEN, &[3, 0, 0, 6, 1]),
        count(3),
    ];
    let database = database();
    for (name, scroll_type) in [("pixel_pan", 0), ("pixel_pan_loop", 3)] {
        let mut start = case(name, &database, vec![looping(1, commands.clone())]);
        start.maps[0].scroll_type = scroll_type;
        let case = Case {
            frames: 1400,
            keys: walk,
            ..start
        };
        let game = compare_with_original(&case);
        assert!(game.variables.get(3) > 0);
        save_and_go_on(&case, &[70, 150, 260, 330]);
    }
}

/// The command `Call system functions` of the patch
#[test]
fn system_functions() {
    let call = |parameters: &[i32]| command(C::OPEN_SAVE_MENU, parameters);
    let functions: Vec<Vec<i32>> = [1, 2, 3, 4, 6, 0, 99]
        .map(|function| vec![function])
        .into_iter()
        .chain((200..210).map(|function| vec![function, 0, 1, 0, 0]))
        .chain((202..205).map(|function| vec![function, 0, 1, 0, 1]))
        .chain([vec![202, 0, 3, 0, 0], vec![203, 0, 9, 0, 1]])
        .collect();
    let commands: Vec<_> = functions
        .iter()
        .flat_map(|function| [call(function), count(1), wait(1)])
        .collect();
    fn keys(frame: i32) -> Vec<Button> {
        match frame % 40 {
            25 => vec![Button::Cancel],
            _ => vec![],
        }
    }
    let database = database();
    for (name, options) in [
        ("system_functions", BOTH),
        ("system_functions_maniac", MANIAC),
    ] {
        let game = compare_with_original(&Case {
            options,
            frames: 1300,
            keys,
            ..case(name, &database, vec![script(1, commands.clone())])
        });
        assert_eq!(game.variables.get(1), functions.len() as i32);
    }
}
