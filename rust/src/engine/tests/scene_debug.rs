//! The debug menu, compared with the original. It is opened with the command "Call system
//! functions" of the Maniac patch: the headless front end has no test play.

use super::scene_menu::{images, menu_database, presses};
use super::*;
use crate::lcf::{self, EventCommand as C};

const BOTH: &[&str] = &["--patch-maniac", "1", "--patch-easyrpg"];
/// The menu stays in the middle of larger screens
const WIDE: &str = "[Video]\nGameResolution=widescreen\n";
const ULTRAWIDE: &str = "[Video]\nGameResolution=ultrawide\n";

const DOWN: Button = Button::Down;
const UP: Button = Button::Up;
const LEFT: Button = Button::Left;
const RIGHT: Button = Button::Right;
const OK: Button = Button::Decision;
const BACK: Button = Button::Cancel;
const SHIFT: Button = Button::Shift;

fn open() -> EventCommand {
    command(C::OPEN_SAVE_MENU, &[5])
}

/// The keys from the main menu to the entry with this number
fn entry(number: i32) -> Vec<Button> {
    let mut keys = Vec::new();
    if number > 10 {
        keys.push(RIGHT);
    }
    keys.extend(vec![DOWN; ((number - 1) % 10) as usize]);
    keys.push(OK);
    keys
}

fn keys_of(parts: &[&[Button]]) -> Vec<Button> {
    parts.concat()
}

fn debug_case<'a>(
    name: &'a str,
    database: &'a Database,
    mut commands: Vec<EventCommand>,
    others: Vec<lcf::Event>,
) -> Case<'a> {
    commands.push(command(C::ERASE_EVENT, &[]));
    let mut events = vec![event(1, 1, 1, EventPage::TRIGGER_AUTO_START, commands)];
    events.extend(others);
    Case {
        pixels: Some(2),
        files: images(),
        options: BOTH,
        ..Case::new(name, database, vec![map_with(events)])
    }
}

fn parallel(id: i32, commands: Vec<EventCommand>) -> lcf::Event {
    event(id, id + 2, 5, EventPage::TRIGGER_PARALLEL, commands)
}

/// The list of events skips the first parallel one, shows another one than it names and has a
/// second line with actions; the flags that an event has switched have their own window.
#[test]
fn running_events() {
    fn keys(frame: i32) -> Vec<Button> {
        let view = [OK, DOWN, RIGHT, LEFT, LEFT, OK, DOWN, BACK];
        let rows: Vec<Button> = (0..6).flat_map(|_| [&view[..], &[DOWN]].concat()).collect();
        let keys = keys_of(&[&entry(17), &[OK], &rows, &[LEFT, BACK, BACK, BACK]]);
        presses(frame - 40, &keys)
    }
    let mut database = menu_database(2003);
    let waiting = |name: &str, id| lcf::CommonEvent {
        name: name.into(),
        ..common_event(id, EventPage::TRIGGER_PARALLEL, 0, vec![wait(30)])
    };
    database.commonevents = vec![
        waiting("Ticking", 1),
        waiting("A common event with a very long name", 2),
    ];
    let wander = vec![
        command(C::MOVE_EVENT, &[10005, 8, 0, 0, 23, 23, 23]),
        command(C::PROCEED_WITH_MOVEMENT, &[]),
    ];
    let nested = vec![command(C::CALL_EVENT, &[0, 1, 0]), wait(20)];
    let others = vec![
        parallel(2, vec![wait(50)]),
        parallel(3, wander),
        parallel(4, nested),
    ];
    let flags = [("maniac", 1), ("dynrpg", 0), ("pic-unlock", 1)]
        .map(|(name, on)| text_command(C::EASYRPG_SET_INTERPRETER_FLAG, 0, name, &[0, on]));
    let mut commands = flags.to_vec();
    commands.extend([wait(3), open(), count(1), wait(2), open(), count(2)]);
    for (name, config) in [("debug-events", None), ("debug-events-wide", Some(WIDE))] {
        let game = compare_with_original(&Case {
            frames: 600,
            keys,
            config,
            ..debug_case(name, &database, commands.clone(), others.clone())
        });
        assert_eq!(game.variables.get(1), 1, "{name}: the menu was not left");
    }
}

/// A string in the view with line breaks, numbers of variables and as JSON; long strings and
/// empty lines in the list with and without details.
#[test]
fn strings() {
    fn keys(frame: i32) -> Vec<Button> {
        let switches = [OK, DOWN, OK, DOWN, OK, UP, OK, UP, OK];
        let scroll = [DOWN; 14];
        let look = keys_of(&[&[OK], &switches, &scroll, &[BACK, DOWN]]);
        let keys = keys_of(&[
            &entry(15),
            &[SHIFT, DOWN, SHIFT, SHIFT, UP, OK],
            &look,
            &look,
            &look,
            &[
                OK, BACK, BACK, SHIFT, OK, DOWN, DOWN, OK, DOWN, OK, BACK, BACK, BACK, BACK,
            ],
        ]);
        presses(frame, &keys)
    }
    let database = menu_database(2003);
    let set = |id: i32, text: &str| {
        text_command(
            C::MANIAC_CONTROL_STRINGS,
            0,
            text,
            &[0, id, id, 0, 0, 0, 0, 0],
        )
    };
    let long = "A line that is much too long for one row of the window, with some words \
                to break it at and \\v[1] in it.";
    let lines = format!("{long}\n\nshort\nAnotherlinewithoutanyspaceswhichisalsotoolongforit\n");
    let json = r#"{"name":"Aina","list":[1,2,3],"long":"words words words words words words"}"#;
    let read = r#"/name{}"#;
    let commands = vec![
        set_variable(1, 7),
        set(1, &lines),
        set(2, json),
        set(3, "\n\nnot read {\"a\":1}\n\nend"),
        // Reads string 2 as JSON
        text_command(
            C::EASYRPG_PROCESS_JSON,
            0,
            read,
            &[0, 0, 1, 2, 0, 2, 0, 9, 0, 5, 0],
        ),
        set(120, "far away"),
        open(),
        count(2),
    ];
    let game = compare_with_original(&Case {
        frames: 900,
        keys,
        ..debug_case("debug-strings", &database, commands, Vec::new())
    });
    assert_eq!(game.variables.get(2), 1, "the menu was not left");
}

/// Texts that no game has: more lines than an image can have, rows without an end, brackets in
/// brackets, and commands that are cut off or have wrong numbers.
#[test]
fn strings_out_of_the_ordinary() {
    fn keys(frame: i32) -> Vec<Button> {
        let look = [OK, UP, DOWN, OK, DOWN, OK, DOWN, OK, UP, UP, UP, UP, BACK];
        let keys = keys_of(&[&entry(15), &[OK, OK], &look, &[BACK, BACK, BACK]]);
        presses(frame, &keys)
    }
    let database = menu_database(2003);
    let lines = |count: i32| {
        let lines: Vec<String> = (0..count).map(|n| format!("line {n}")).collect();
        lines.join("\n")
    };
    let texts = [
        ("lines", lines(2043)),
        ("more-lines", lines(2050)),
        ("empty-lines", "\n".repeat(3000)),
        ("long-row", "あx".repeat(5000)),
        ("words", "word ".repeat(12000)),
        ("brackets", "[".repeat(1100) + &"]".repeat(1100)),
        (
            "keys",
            r#"{"k":1,"k":2,"":[],"\u0000":[{},1e-7,-0.0]}"#.into(),
        ),
        (
            "commands",
            "\\v[".repeat(500) + "\\n[-1]\\n[99999999999]\\t[9]\\",
        ),
    ];
    for (name, text) in texts {
        let commands = vec![
            text_command(
                C::MANIAC_CONTROL_STRINGS,
                0,
                &text,
                &[0, 1, 1, 0, 0, 0, 0, 0],
            ),
            text_command(
                C::EASYRPG_PROCESS_JSON,
                0,
                "/0{}",
                &[0, 0, 1, 1, 0, 2, 0, 9, 0, 5, 0],
            ),
            open(),
            count(2),
        ];
        let name = format!("debug-strings-{name}");
        let game = compare_with_original(&Case {
            frames: 300,
            keys,
            ..debug_case(&name, &database, commands, Vec::new())
        });
        assert_eq!(game.variables.get(2), 1, "{name}: the menu was not left");
    }
}

/// Pictures with effects, sheets and texts, and what there is to know about them
#[test]
fn pictures() {
    fn keys(frame: i32) -> Vec<Button> {
        let look: Vec<Button> = (0..5).flat_map(|_| [OK, BACK, DOWN]).collect();
        let keys = keys_of(&[
            &entry(16),
            &[OK, OK],
            &look,
            &[BACK, DOWN, OK, BACK, BACK, BACK],
        ]);
        presses(frame, &keys)
    }
    let database = menu_database(2003);
    let show = |id: i32, name: &str, effect: [i32; 2]| {
        let mut p = [0; 17];
        p[..6].copy_from_slice(&[id, 0, 160, 120, 0, 150]);
        p[8..12].copy_from_slice(&[80, 100, 110, 100]);
        p[12..14].copy_from_slice(&effect);
        p[14] = 20;
        text_command(C::SHOW_PICTURE, 0, name, &p)
    };
    let text = |id: i32, content: &str| {
        let mut p = [0; 24];
        p[..6].copy_from_slice(&[1 << 24, id, 20, 20, 100, 0]);
        p[6..10].fill(100);
        p[14] = 4 << 16;
        p[15..18].copy_from_slice(&[7, 0, 0x61]);
        p[20] = 12;
        p[23] = 100;
        let texts = format!("\u{1}{content}\u{1}\u{1}");
        text_command(C::MANIAC_SHOW_STRING_PICTURE, 0, &texts, &p)
    };
    let commands = vec![
        show(1, "a name that is rather long", [1, 5]),
        show(2, "faces", [2, 3]),
        text(3, "Two lines\nof a text that is long"),
        text(4, "Hi"),
        show(5, "faces", [0, 0]),
        command(
            C::MOVE_PICTURE,
            &[5, 0, 10, 10, 0, 50, 0, 100, 100, 100, 100, 0, 0, 0, 100],
        ),
        open(),
        count(2),
    ];
    let screens = [
        ("debug-pictures", None),
        ("debug-pictures-ultrawide", Some(ULTRAWIDE)),
    ];
    for (name, config) in screens {
        let game = compare_with_original(&Case {
            frames: 600,
            keys,
            config,
            ..debug_case(name, &database, commands.clone(), Vec::new())
        });
        assert_eq!(game.variables.get(2), 1, "{name}: the menu was not left");
    }
}

/// Where the cursor was and what was typed stays after the menu is left, until there is a new
/// map.
#[test]
fn positions_and_numbers() {
    fn keys(frame: i32) -> Vec<Button> {
        // A negative variable on the second page of the list
        let variable = [
            OK, DOWN, OK, LEFT, DOWN, UP, RIGHT, UP, UP, OK, LEFT, RIGHT, DOWN, DOWN, OK,
        ];
        let gold = [UP, UP, OK];
        let first = keys_of(&[
            &entry(4),
            &[RIGHT],
            &variable,
            &[BACK, BACK, BACK],
            &[UP, UP, UP],
            &entry(5),
            &gold,
            &[BACK],
        ]);
        let second = keys_of(&[&[OK, BACK, BACK]]);
        // A map and a place; back to the X and on to the Y, which was remembered
        let place = [OK, DOWN, OK, UP, UP, OK, UP, BACK, OK, UP, OK];
        let third = keys_of(&[&[DOWN, DOWN, DOWN, OK], &place]);
        let after = keys_of(&[&entry(4), &[BACK, BACK, BACK]]);
        match frame {
            ..600 => presses(frame, &first),
            600..800 => presses(frame - 600, &second),
            800..1100 => presses(frame - 800, &third),
            _ => presses(frame - 1100, &after),
        }
    }
    let mut database = menu_database(2000);
    database.variables = (1..=130)
        .map(|id| lcf::Variable {
            id,
            name: format!("Number {id}"),
        })
        .collect();
    let commands = vec![
        open(),
        count(2),
        wait(30),
        open(),
        count(2),
        wait(30),
        open(),
    ];
    let mut case = debug_case("debug-positions", &database, commands, Vec::new());
    let after = vec![wait(10), open(), count(3), command(C::ERASE_EVENT, &[])];
    let arrival = event(1, 1, 1, EventPage::TRIGGER_AUTO_START, after);
    case.maps.push(map_with(vec![arrival]));
    case.tree = tree();
    let game = compare_with_original(&Case {
        frames: 1400,
        keys,
        ..case
    });
    assert_eq!(game.map_id(), 2, "not on the second map");
    assert_eq!(game.variables.get(3), 1, "the menu was not left there");
}

/// Which maps of a tree that is not sorted are in the list, and which can be chosen
#[test]
fn maps_out_of_order() {
    fn keys(frame: i32) -> Vec<Button> {
        let lines: Vec<Button> = (0..9).flat_map(|_| [DOWN, OK, BACK, BACK]).collect();
        let keys = keys_of(&[&entry(8), &[OK], &lines, &[BACK, BACK, BACK]]);
        presses(frame, &keys)
    }
    let database = menu_database(2003);
    let commands = vec![open(), count(2)];
    let mut case = debug_case("debug-map-tree", &database, commands, Vec::new());
    for (number, map) in case.tree.maps.iter_mut().enumerate() {
        map.name = format!("Map number {number}");
    }
    case.tree.maps[2].r#type = lcf::TreeMap::MAP_TYPE_AREA;
    // The search in halves of the original finds 5, but not 6 and 7
    case.tree.maps.swap(3, 8);
    let game = compare_with_original(&Case {
        frames: 500,
        keys,
        ..case
    });
    assert_eq!(game.variables.get(2), 1, "the menu was not left");
}

/// The cursor of the main menu is heard twice, because a window that is never shown listens to
/// the same keys, until the first time that a view is left.
#[test]
fn a_window_that_nobody_sees() {
    fn keys(frame: i32) -> Vec<Button> {
        let keys = keys_of(&[
            &[
                DOWN,
                UP,
                UP,
                Button::PageDown,
                Button::PageUp,
                LEFT,
                RIGHT,
                LEFT,
            ],
            &entry(3),
            &[DOWN, OK, UP, BACK, UP, DOWN, BACK, DOWN, BACK],
        ]);
        presses(frame, &keys)
    }
    let mut database = menu_database(2003);
    database.system.cursor_se.name = "cursor".into();
    let mut case = debug_case(
        "debug-hidden-window",
        &database,
        vec![open(), count(2)],
        Vec::new(),
    );
    case.files.push(("Sound/cursor.wav", wave(8000, 1, 800)));
    let game = compare_with_original(&Case {
        frames: 400,
        keys,
        sound: true,
        ..case
    });
    assert_eq!(game.variables.get(2), 1, "the menu was not left");
}
