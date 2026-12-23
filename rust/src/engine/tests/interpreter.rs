//! Commands of the interpreter itself, for pictures and for keys.

use super::*;
use crate::engine::game::Game;
use crate::gfx::image::files;
use EventCommand as C;

/// Every kind of engine: option of the command line and version of the database
const ENGINES: [(&str, i32); 6] = [
    ("rpg2k", 2000),
    ("rpg2kv150", 2000),
    ("rpg2ke", 2000),
    ("rpg2k3", 2003),
    ("rpg2k3v105", 2003),
    ("rpg2k3e", 2003),
];

/// Plays events on a map that is larger than the screen in some of the engines. They come from
/// a function because the number of parameters depends on the engine.
fn in_engines(
    engines: &[(&str, i32)],
    name: &str,
    case: &Case,
    events: impl Fn(&str) -> Vec<Event>,
) -> Vec<Game> {
    let play = |(engine, ldb_id): (&str, i32)| {
        let mut database = case.database.clone();
        database.system.ldb_id = ldb_id;
        let mut options = vec!["--engine", engine];
        options.extend(case.options);
        let mut maps = case.maps.clone();
        maps.insert(0, map_of_size(40, 30, events(engine)));
        compare_with_original(&Case {
            name: &format!("{name}-{engine}"),
            database: &database,
            maps,
            tree: case.tree.clone(),
            options: &options,
            files: case.files.clone(),
            ..*case
        })
    };
    engines.iter().copied().map(play).collect()
}

/// Sets variables `first`, `first + 1` and so on.
fn set_variables(first: i32, values: &[i32]) -> Vec<EventCommand> {
    let set = |(id, value): (i32, &i32)| command(C::CONTROL_VARS, &[0, id, id, 0, 0, *value, 0]);
    (first..).zip(values).map(set).collect()
}

fn wait(tenths: i32) -> EventCommand {
    command(C::WAIT, &[tenths])
}

fn parallel(id: i32, commands: Vec<EventCommand>) -> Event {
    event(id, id, 14, EventPage::TRIGGER_PARALLEL, commands)
}

/// Numbers for commands that try many values
struct Numbers(u32);

impl Numbers {
    fn below(&mut self, count: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (self.0 >> 16) % count
    }

    fn one_of(&mut self, values: &[i32]) -> i32 {
        values[self.below(values.len() as u32) as usize]
    }

    fn between(&mut self, first: i32, last: i32) -> i32 {
        first + self.below((last - first + 1) as u32) as i32
    }
}

/// Shows, moves and erases pictures with all kinds of parameters, those of the PicPointer
/// patch and wrong ones too. Variables 1 to 21 have numbers for them.
fn picture_commands(numbers: &mut Numbers, engine: &str, count: i32) -> Vec<EventCommand> {
    let mut commands = Vec::new();
    // A map can come from another version, then it has more or less parameters
    let long = |numbers: &mut Numbers| (engine == "rpg2k3e") != (numbers.below(8) == 0);
    for _ in 0..count {
        let id = numbers.one_of(&[1, 1, 2, 2, 3, 4, 7, 10001, 10003, 50002]);
        let mut p = vec![
            id,
            numbers.one_of(&[0, 0, 0, 1]),
            numbers.between(1, 20),
            numbers.between(1, 20),
            numbers.one_of(&[0, 0, 1]),
            numbers.one_of(&[100, 100, 0, 50, 173, 2000, 2500, -5, 10005]),
            numbers.one_of(&[0, 0, 30, 100, 101, -1, 10006]),
            numbers.one_of(&[0, 1]),
            numbers.one_of(&[100, 0, 57, 200]),
            numbers.one_of(&[100, 13]),
            numbers.one_of(&[100, 199]),
            numbers.one_of(&[100, 0, 200]),
            numbers.one_of(&[0, 0, 1, 1, 2, 2, 5]),
            numbers.one_of(&[0, 1, 2, 7, 10, 100, -3]),
        ];
        if p[1] == 0 {
            p[2] = numbers.between(-50, 400);
            p[3] = numbers.between(-50, 300);
        }
        match numbers.below(8) {
            0..=2 => {
                if numbers.below(4) != 0 {
                    p.push(numbers.one_of(&[0, 45, 100, 10007]));
                }
                if long(numbers) {
                    p.resize(15, 20);
                    p.extend([
                        0,
                        0,
                        numbers.one_of(&[0, 0, 1]),
                        numbers.one_of(&[0, 1, 2, 4, 9]),
                        numbers.one_of(&[0, 0, 3, 8]),
                        numbers.one_of(&[0, 0, 1]),
                        numbers.one_of(&[0, 0, 1]),
                        numbers.one_of(&[0, 1, 3]),
                        numbers.one_of(&[1, 2, 0]),
                        numbers.one_of(&[0, 1, 2, 2]),
                        numbers.one_of(&[1, 2, 3, 6]),
                        numbers.one_of(&[0, 1]),
                        numbers.one_of(&[0, 1, 7]),
                        numbers.one_of(&[0, 0, 1, 4]),
                        numbers.one_of(&[0, 1, 2, 3, 0x70, 0x31]),
                    ]);
                    if p[17] == 1 {
                        p[0] = numbers.between(1, 4);
                    }
                    for (mode, value) in [(20, 5), (21, 6)] {
                        if p[mode] == 1 {
                            p[value] = numbers.between(1, 20);
                        }
                    }
                }
                let name = ["", "Tree", "Sheet0001", "x", "Bäume007"];
                let name = name[numbers.below(5) as usize];
                commands.push(text_command(C::SHOW_PICTURE, 0, name, &p));
            }
            3..=5 => {
                p.push(numbers.one_of(&[0, 1, 2, 5, 11, 30, 10002, -4]));
                p.push(numbers.one_of(&[0, 0, 1]));
                if long(numbers) {
                    p.extend([
                        0,
                        numbers.one_of(&[0, 0, 1]),
                        0,
                        0,
                        numbers.one_of(&[0, 0, 1]),
                        numbers.one_of(&[0, 0, 1]),
                    ]);
                    if p[17] == 1 {
                        p[0] = numbers.between(1, 4);
                    }
                    for (mode, value) in [(20, 5), (21, 6)] {
                        if p[mode] == 1 {
                            p[value] = numbers.between(1, 20);
                        }
                    }
                } else if numbers.below(2) == 0 {
                    p.push(numbers.one_of(&[0, 70, 10006]));
                }
                commands.push(command(C::MOVE_PICTURE, &p));
            }
            6 => {
                let mut p = vec![id];
                if long(numbers) {
                    p.push(numbers.one_of(&[0, 0, 1, 2, 3, 5]));
                    p.push(numbers.between(1, 5));
                    if p[1] > 0 {
                        p[0] = numbers.between(1, 4);
                    }
                }
                commands.push(command(C::ERASE_PICTURE, &p));
            }
            _ => commands.push(wait(numbers.between(0, 3))),
        }
    }
    commands
}

/// Walks far enough to scroll the map in both directions.
fn walks(frame: i32) -> Vec<Button> {
    match frame / 50 % 4 {
        0 => vec![Button::Right],
        1 => vec![Button::Down],
        2 => vec![Button::Left],
        _ => vec![Button::Up],
    }
}

/// Numbers for `picture_commands`: IDs, positions, zooms and transparencies
const PICTURE_VARIABLES: [i32; 21] = [
    2, 5, 1, 6, 80, 40, 3, 12, 150, 99, 7, 20, 60, 1, 33, 250, 10, 3, 77, 4, -3,
];

/// Many different pictures while the map scrolls, in each engine, with their commands in any
/// order.
#[test]
fn pictures() {
    let database = database();
    let case = Case {
        frames: 200,
        keys: walks,
        ..Case::new("", &database, vec![])
    };
    in_engines(&ENGINES, "pictures", &case, |engine| {
        let mut numbers = Numbers(7);
        let mut commands = set_variables(1, &PICTURE_VARIABLES);
        commands.extend(picture_commands(&mut numbers, engine, 120));
        let slow = picture_commands(&mut numbers, engine, 30);
        let slow = slow.into_iter().flat_map(|command| [command, wait(1)]);
        // The number of the picture and of its file from two variables, then without the file
        let numbered = |id| {
            let parameters = [id, 0, 9, 9, 0, 100, 0, 0, 100, 100, 100, 100, 0, 0];
            text_command(C::SHOW_PICTURE, 0, "Sheet9999", &parameters)
        };
        let named = [numbered(50012), numbered(50020), wait(0)];
        vec![
            parallel(1, commands),
            parallel(2, slow.collect()),
            parallel(3, named.to_vec()),
        ]
    });
}

/// A wrong number of a picture ends the game.
#[test]
fn invalid_pictures() {
    let database = database();
    let commands = [
        (C::SHOW_PICTURE, vec![0; 14]),
        (C::MOVE_PICTURE, vec![-3; 16]),
        (C::ERASE_PICTURE, vec![0]),
        // Counted from the variable, there are no other IDs
        (C::ERASE_PICTURE, vec![-1, 0]),
    ];
    for (number, (code, parameters)) in commands.into_iter().enumerate() {
        let show = command(C::SHOW_PICTURE, &[3; 14]);
        let commands = vec![show, wait(1), command(code, &parameters), count(1)];
        for (engine, _) in [ENGINES[0], ENGINES[5]] {
            let game = compare_with_original(&Case {
                options: &["--engine", engine],
                ..Case::new(
                    &format!("invalid-picture-{number}-{engine}"),
                    &database,
                    vec![map_with(vec![parallel(1, commands.clone())])],
                )
            });
            assert!(game.report.error.is_some());
        }
    }
}

/// Without the patch for pictures the number 50001 makes this many of them. All of them are in
/// the state, and those that were never shown count their frames.
#[test]
fn many_pictures() {
    let mut database = database();
    for (engine, ldb_id) in [ENGINES[0], ENGINES[5]] {
        database.system.ldb_id = ldb_id;
        let show = |id| text_command(C::SHOW_PICTURE, 0, "Tree", &[id, 0, 9, 9, 1, 100, 0, 0]);
        let mut moved = vec![20001, 0, 50, 50, 0, 100, 0, 0, 100, 100, 100, 100, 0, 0];
        moved.extend([3, 0]);
        let commands = vec![
            show(3),
            wait(0),
            command(C::ERASE_PICTURE, &[70000]),
            command(C::MOVE_PICTURE, &moved),
            wait(1),
            show(50001),
            command(C::ERASE_PICTURE, &[3]),
        ];
        let game = compare_with_original(&Case {
            frames: 12,
            options: &["--engine", engine],
            ..Case::new(
                &format!("many-pictures-{engine}"),
                &database,
                vec![map_with(vec![parallel(1, commands)])],
            )
        });
        assert_eq!(game.pictures.count(), 50001);
    }
}

/// While there is a message, only the English versions and a patch go on with pictures.
#[test]
fn pictures_wait_for_messages() {
    let database = database();
    let mut picture = vec![1, 0, 9, 9, 0, 100, 0, 0, 100, 100, 100, 100, 0, 0];
    let show = text_command(C::SHOW_PICTURE, 0, "Tree", &picture);
    picture.extend([1, 0]);
    let move_ = command(C::MOVE_PICTURE, &picture);
    let erase = command(C::ERASE_PICTURE, &[1]);
    let events = |_: &str| {
        let text = text_command(C::SHOW_MESSAGE, 0, "Hello", &[]);
        let talk = vec![wait(1), text.clone(), wait(3), text.clone(), wait(3), text];
        let talk = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, talk);
        let mut talk = [talk, event(9, 9, 9, EventPage::TRIGGER_ACTION, vec![])];
        talk[0].pages[0].event_commands.push(wait(100));
        let pictures =
            |id, command: &EventCommand| parallel(id, vec![command.clone(), count(id), wait(id)]);
        let mut events = talk.to_vec();
        events.extend([pictures(2, &show), pictures(3, &move_), pictures(4, &erase)]);
        events
    };
    let case = Case {
        frames: 200,
        keys: taps,
        ..Case::new("", &database, vec![])
    };
    let games = in_engines(&ENGINES, "pictures-wait", &case, events);
    let counts: Vec<i32> = games.iter().map(|game| game.variables.get(2)).collect();
    assert!(counts[0] < counts[2] && counts[3] < counts[5], "{counts:?}");
    in_engines(
        &[ENGINES[0], ENGINES[4]],
        "pictures-unlocked",
        &Case {
            options: &["--patch-pic-unlock"],
            ..case
        },
        events,
    );
}

/// Buttons for the key commands: always some of them, for one or more frames. Not those of the
/// mouse, the program to compare with is built without one.
fn all_buttons(frame: i32) -> Vec<Button> {
    use Button::*;
    const BUTTONS: [Button; 17] = [
        Down, Left, Right, Up, Decision, Cancel, Shift, N0, N3, N9, Plus, Minus, Multiply, Divide,
        Period, N1, N5,
    ];
    let mut numbers = Numbers(frame as u32 / 5);
    let mut buttons = Vec::new();
    for _ in 0..numbers.below(4) {
        buttons.push(BUTTONS[numbers.below(BUTTONS.len() as u32) as usize]);
    }
    if frame % 5 > 2 {
        buttons.clear();
    }
    buttons
}

/// The key command with the parameters of each version, with and without waiting.
#[test]
fn key_input() {
    let database = database();
    let case = Case {
        frames: 250,
        keys: all_buttons,
        ..Case::new("", &database, vec![])
    };
    let events = |maniac: bool| {
        move |_: &str| {
            // Number of parameters of 2000, 2000 1.50, 2003 and 2003 1.05
            let mut numbers = Numbers(3);
            let mut key_command = |variable, wait: i32| {
                let count = numbers.one_of(&[5, 6, 7, 10, 10, 9, 14, 14]);
                let on = |numbers: &mut Numbers| match maniac {
                    // Without 2, the bit for the mouse
                    true => numbers.one_of(&[0, 1, 4, 5]),
                    false => numbers.one_of(&[0, 1, 1]),
                };
                let mut parameters = vec![variable, wait];
                parameters.extend((2..count).map(|_| on(&mut numbers)));
                if count > 7 {
                    parameters[7] = variable + 40;
                }
                command(C::KEY_INPUT_PROC, &parameters)
            };
            let direct = (1..30).flat_map(|id| [key_command(id, 0), wait(0)]);
            let direct = parallel(1, direct.collect());
            let mut waits = |event_id, first: i32| {
                let ids = first..first + 5;
                let waits = ids.flat_map(|id| [key_command(id, 1), count(id + 5)]);
                parallel(event_id, waits.collect())
            };
            vec![direct, waits(2, 31), waits(3, 91)]
        }
    };
    let games = in_engines(&ENGINES, "key-input", &case, events(false));
    for game in games {
        let set = (1..30).filter(|id| game.variables.get(*id) > 0).count();
        let waited = (36..=40).chain(96..=100);
        let waited: i32 = waited.map(|id| game.variables.get(id)).sum();
        assert!(set > 2 && waited > 2, "{set} {waited}");
    }
    let maniac = Case {
        options: &["--patch-maniac"],
        ..case
    };
    in_engines(
        &[ENGINES[1], ENGINES[3], ENGINES[5]],
        "key-input-maniac",
        &maniac,
        events(true),
    );
}

/// The Maniac patch: the mouse comes before every key.
#[test]
fn mouse_input() {
    let mut events = vec![parallel(1, vec![])];
    let keys = [1, 0, 1, 3, 3, 1, 1, 0, 0, 3, 3, 1, 1, 3];
    let commands = &mut events[0].pages[0].event_commands;
    commands.extend([command(C::KEY_INPUT_PROC, &keys), wait(0)]);
    let mut game = game(events);
    game.env.config.patch_maniac = 1;
    for (button, value) in [
        (Button::MouseLeft, 1005),
        (Button::MouseRight, 1006),
        (Button::MouseMiddle, 1007),
        (Button::ScrollUp, 1004),
        (Button::ScrollDown, 1001),
    ] {
        update_map_with(&mut game, &[button, Button::N9]);
        update_map_with(&mut game, &[button, Button::N9]);
        assert_eq!(game.variables.get(1), value);
    }
}

/// Scripts in comments and variables that start something are reported, but only with their patch.
#[test]
fn missing_patches() {
    let comment = |code, text: &str| (code, vec![text_command(code, 0, text, &[])]);
    let cases = [
        comment(C::COMMENT, "@effect"),
        comment(C::COMMENT, "$v[1] = 2"),
        comment(C::COMMENT, "@easyrpg_add 1, 2"),
        (C::CONTROL_VARS, set_variables(5, &[90, 0, 1])),
        (
            C::CONTROL_VARS,
            vec![command(C::CONTROL_VARS, &[1, 2, 5, 0, 0, 1, 0])],
        ),
    ];
    let patches: [fn(&mut Game); 5] = [
        |_| {},
        |game| game.env.config.patch_dynrpg = true,
        |game| game.env.config.patch_destiny = true,
        |game| game.env.config.patch_easyrpg = true,
        |game| game.env.config.patch_powermode = 1,
    ];
    let reported = [
        [false; 5],
        [true, false, true, false, false],
        [false, true, false, false, false],
        [false, false, true, false, false],
        [false, false, false, true, true],
    ];
    for (set_patch, reported) in patches.iter().zip(reported) {
        for ((code, commands), reported) in cases.iter().zip(reported) {
            let mut commands = commands.clone();
            // These are never the start of a script
            commands.push(text_command(C::COMMENT, 0, "effect", &[]));
            commands.push(text_command(C::COMMENT_2, 0, "@effect", &[]));
            let mut game = game(vec![parallel(1, commands)]);
            set_patch(&mut game);
            update_map(&mut game);
            let expected: Vec<i32> = reported.then_some(*code).into_iter().collect();
            assert!(game.report.missing_commands.iter().eq(&expected));
        }
    }
}

/// A command that waits for a key stands still while there is a message.
#[test]
fn key_input_and_message() {
    let database = database();
    let case = Case {
        frames: 200,
        keys: taps,
        ..Case::new("", &database, vec![])
    };
    in_engines(&ENGINES, "key-message", &case, |_| {
        let key = |id, wait| command(C::KEY_INPUT_PROC, &[id, wait, 1, 1, 1]);
        let text = text_command(C::SHOW_MESSAGE, 0, "Hello", &[]);
        let talk = vec![key(1, 1), text, count(2), key(3, 0), wait(5)];
        vec![
            event(1, 5, 5, EventPage::TRIGGER_AUTO_START, talk),
            parallel(2, vec![key(4, 1), count(5), wait(1), key(6, 0)]),
        ]
    });
}

/// Counts in `variable` if the condition is met and in the next one if not.
fn branch(variable: i32, name: &str, parameters: &[i32]) -> [EventCommand; 5] {
    [
        text_command(C::CONDITIONAL_BRANCH, 0, name, parameters),
        count_in(1, variable),
        command(C::ELSE_BRANCH, &[]),
        count_in(1, variable + 1),
        command(C::END_BRANCH, &[]),
    ]
}

/// Changes the state that conditions and values are about: money, items, party, equipment,
/// states, timers, switches and variables 1 to 9.
fn prepare(numbers: &mut Numbers) -> Vec<EventCommand> {
    let mut commands = set_variables(1, &[0, 1, 2, 3, 4, 5, 10005, 10001, -7]);
    commands.extend([
        command(C::CONTROL_SWITCHES, &[1, 2, 4, 0]),
        command(C::CHANGE_GOLD, &[0, 0, 100]),
        command(C::CHANGE_ITEMS, &[0, 0, 3, 0, 2]),
        command(C::CHANGE_ITEMS, &[0, 0, 7, 0, 1]),
        command(C::CHANGE_ITEMS, &[0, 0, 1, 0, 1]),
        command(C::CHANGE_PARTY_MEMBERS, &[0, 0, 1]),
        command(C::CHANGE_PARTY_MEMBERS, &[0, 0, 3]),
        command(C::CHANGE_EQUIPMENT, &[1, 1, 0, 0, 3]),
        command(C::CHANGE_HP, &[1, 3, 1, 0, 40, 0]),
        command(C::CHANGE_CONDITION, &[1, 3, 0, 2]),
        command(C::CHANGE_EXP, &[1, 1, 0, 0, 300, 0]),
        command(C::TIMER_OPERATION, &[0, 0, 4, 1, 0, 0]),
        command(C::TIMER_OPERATION, &[1, 0, 4, 1, 0, 0]),
        command(C::TIMER_OPERATION, &[0, 0, 7, 1, 0, 1]),
        command(C::TIMER_OPERATION, &[1, 0, 7, 1, 0, 1]),
        command(C::PLAY_BGM, &[0, 100, 100, 50]),
        wait(numbers.between(0, 2)),
    ]);
    commands
}

/// All kinds of conditions, with values that exist and others
#[test]
fn conditional_branches() {
    const CHARACTERS: [i32; 9] = [1, 2, 10001, 10002, 10003, 10004, 10005, 0, 99];
    let play = |ldb_id: i32, engine: &str, maniac: bool| {
        let mut numbers = Numbers(5);
        let n = &mut numbers;
        let mut commands = prepare(n);
        let mut variable = 100;
        let mut add = |commands: &mut Vec<EventCommand>, name: &str, parameters: &[i32]| {
            commands.extend(branch(variable, name, parameters));
            variable += 2;
        };
        for id in 0..=5 {
            for mode in 0..=2 {
                add(&mut commands, "", &[0, id, mode, 0, 0, 0]);
            }
        }
        for operator in 0..=6 {
            for mode in 0..=2 {
                let (left, right) = (n.between(1, 9), n.between(0, 6));
                add(&mut commands, "", &[1, left, mode, right, operator, 0]);
            }
        }
        for (kind, value) in [(2, 3), (3, 100), (3, 99), (3, 101), (10, 6)] {
            for mode in 0..=2 {
                add(&mut commands, "", &[kind, value, mode, 0, 0, 0]);
            }
        }
        for item in [1, 2, 3, 4, 7, 0, 77] {
            for mode in 0..=1 {
                let variable = i32::from(maniac && item < 5);
                add(&mut commands, "", &[4, item, mode, variable, 0, 0]);
            }
        }
        for actor in [1, 2, 3, 0, 55] {
            for (kind, value) in [
                (0, 0),
                (1, 0),
                (2, 1),
                (2, 3),
                (3, 10),
                (3, 90),
                (4, 1),
                (4, 3),
                (5, 1),
                (5, 3),
                (5, 0),
                (6, 1),
                (6, 2),
                (7, 1),
            ] {
                let variable = i32::from(maniac && actor < 4 && kind % 2 == 0);
                add(
                    &mut commands,
                    "Hero3",
                    &[5, actor, kind, value, variable, 0],
                );
            }
        }
        for character in CHARACTERS {
            for direction in 0..=3 {
                add(&mut commands, "", &[6, character, direction, 0, 0, 0]);
            }
            if maniac {
                add(&mut commands, "", &[6, character, 0, 0, 1, 0]);
                add(&mut commands, "", &[6, n.between(1, 8), 2, 1, 0, 0]);
            }
        }
        for vehicle in 0..=4 {
            add(&mut commands, "", &[7, vehicle, 0, 0, 0, 0]);
        }
        for kind in [8, 9, 17, -1] {
            add(&mut commands, "", &[kind, 0, 0, 0, 0, 0]);
        }
        for what in 0..=4 {
            add(&mut commands, "", &[11, what, 0, 0, 0, 0]);
        }
        for kind in [13, 14] {
            for id in 1..=4 {
                add(&mut commands, "", &[kind, id, id % 2, 2, id, 0]);
            }
        }
        if engine == "rpg2k3e" {
            commands.push(command(C::TOGGLE_ATB_MODE, &[]));
            add(&mut commands, "", &[11, 2, 0, 0, 0, 0]);
        }

        // Started by the decision key, by touching it and as a call
        let decision = branch(60, "", &[8, 0, 0, 0, 0, 0]).to_vec();
        let mut calling = decision.clone();
        calling.push(command(C::CALL_EVENT, &[0, 1]));
        calling.extend([wait(1), command(C::CALL_EVENT, &[0, 1])]);
        let mut database = state::party_database(ldb_id);
        let common = branch(70, "", &[8, 0, 0, 0, 0, 0]).to_vec();
        database.commonevents = vec![
            common_event(1, CommonEvent::TRIGGER_CALL, 0, common),
            common_event(2, CommonEvent::TRIGGER_AUTOMATIC, 10, {
                // Has no event of the map
                let mut commands = branch(80, "", &[6, 10005, 2, 0, 0, 0]).to_vec();
                commands.push(command(C::ERASE_EVENT, &[]));
                commands.extend([wait(5), command(C::CONTROL_SWITCHES, &[0, 10, 10, 1])]);
                commands
            }),
        ];
        let mut events = vec![
            parallel(1, commands),
            parallel(
                2,
                vec![command(C::CONTROL_SWITCHES, &[0, 10, 10, 0]), wait(40)],
            ),
            event(3, 0, 1, EventPage::TRIGGER_ACTION, calling.clone()),
            event(4, 1, 0, EventPage::TRIGGER_TOUCHED, calling),
        ];
        events[2].pages[0].layer = EventPage::LAYERS_SAME;
        let mut options = vec!["--engine", engine];
        if maniac {
            options.push("--patch-maniac");
        }
        let keys = |frame: i32| match frame % 60 {
            10..20 => vec![Button::Down],
            25 => vec![Button::Decision],
            40..45 => vec![Button::Right],
            _ => vec![],
        };
        let mut tree = tree();
        tree.start.party_x = 0;
        compare_with_original(&Case {
            frames: 120,
            keys,
            options: &options,
            ..Case::new(
                &format!("branches-{engine}-{maniac}"),
                &database,
                vec![map_with(events)],
            )
        })
    };
    for (engine, ldb_id) in ENGINES {
        let game = play(ldb_id, engine, false);
        let counts = [60, 61, 71, 81].map(|id| game.variables.get(id));
        assert!(!counts.contains(&0), "{counts:?}");
    }
    play(2000, "rpg2kv150", true);
    play(2003, "rpg2k3e", true);
}

/// Values of every kind in single variables and ranges, with each operation
#[test]
fn control_variables() {
    let play = |ldb_id: i32, engine: &str, maniac: bool| {
        let mut n = Numbers(11);
        let mut commands = prepare(&mut n);
        let mut next = 60;
        let mut set = |operand: i32, value: i32, what: i32, mode: i32| {
            next += 1;
            let mut parameters = vec![0, next, next, 0, operand, value, what];
            if maniac {
                parameters.push(mode);
            }
            command(C::CONTROL_VARS, &parameters)
        };
        for item in [1, 3, 7, 0, 77] {
            for what in 0..=2 {
                commands.push(set(4, item, what, i32::from(maniac && item < 5)));
            }
        }
        for actor in [1, 2, 3, 5, 0, 55] {
            for what in (0..=16).filter(|what| !maniac || *what != 16) {
                commands.push(set(5, actor, what, i32::from(maniac && what == 3)));
            }
        }
        for character in [1, 2, 3, 10001, 10002, 10003, 10004, 10005, 0, 99] {
            for what in 0..=7 {
                commands.push(set(6, character, what, 0));
            }
        }
        for what in (0..=14).filter(|what| !(10..=12).contains(what)) {
            commands.push(set(7, what, 0, 0));
        }
        commands.push(set(8, 0, 1, 0));
        if !maniac {
            commands.extend([set(9, 1, 1, 0), set(20, 1, 1, 0)]);
        }

        // Ranges and operations: variables 1 to 9 have small numbers
        let mut calculations = Vec::new();
        for number in 0..80 {
            let target = n.between(20, 40);
            let mode = n.one_of(&[0, 0, 1, 1, 2]);
            let last = match mode {
                0 => target,
                _ => target + n.between(-1, 6),
            };
            let operation = n.between(0, if maniac { 10 } else { 6 });
            let operand = n.between(0, 3);
            let value = match operand {
                0 => n.one_of(&[0, 1, -3, 5, 1000, 9_999_999]),
                3 => n.between(-9, 9),
                _ => n.between(1, 7),
            };
            let target = if mode == 2 { n.between(2, 6) } else { target };
            let what = n.between(-9, 9);
            let parameters = [mode, target, last, operation, operand, value, what];
            calculations.push(command(C::CONTROL_VARS, &parameters));
            let target = n.between(1, 7);
            let last = target + n.between(0, 4);
            let mut parameters = [n.between(0, 2), target, last, n.between(0, 3)];
            if number < 7 {
                // Those of `prepare` again
                parameters = [0, number, number, 0];
            }
            calculations.push(command(C::CONTROL_SWITCHES, &parameters));
            if number % 9 == 0 {
                calculations.push(wait(0));
            }
        }
        let mut walking = event(3, 7, 7, EventPage::TRIGGER_ACTION, vec![]);
        walking.pages[0].move_type = EventPage::MOVE_TYPE_RANDOM;
        walking.pages[0].move_frequency = 8;
        let mut database = state::party_database(ldb_id);
        // Pages that depend on them
        let mut depending = event(4, 9, 9, EventPage::TRIGGER_PARALLEL, vec![count(50)]);
        depending.pages[0].condition.flags.variable = true;
        depending.pages[0].condition.variable_id = 25;
        depending.pages[0].condition.variable_value = 3;
        let mut on_switch = event(5, 10, 9, EventPage::TRIGGER_PARALLEL, vec![count(51)]);
        on_switch.pages[0].condition.flags.switch_a = true;
        on_switch.pages[0].condition.switch_a_id = 4;
        database.commonevents = vec![common_event(
            1,
            CommonEvent::TRIGGER_PARALLEL,
            5,
            // No event of the map
            vec![
                command(C::CONTROL_VARS, &[0, 52, 52, 0, 6, 10005, 1]),
                count(53),
            ],
        )];
        let mut options = vec!["--engine", engine];
        if maniac {
            options.push("--patch-maniac");
        }
        let mut tree = tree();
        tree.start.boat_map_id = 1;
        (tree.start.boat_x, tree.start.boat_y) = (12, 3);
        tree.start.ship_map_id = 2;
        (tree.start.ship_x, tree.start.ship_y) = (2, 1);
        let events = vec![
            parallel(1, commands),
            parallel(2, calculations),
            walking,
            depending,
            on_switch,
        ];
        compare_with_original(&Case {
            frames: 150,
            keys: walks,
            tree,
            options: &options,
            ..Case::new(
                &format!("variables-{engine}-{maniac}"),
                &database,
                vec![map_of_size(40, 30, events)],
            )
        })
    };
    for (engine, ldb_id) in ENGINES {
        let game = play(ldb_id, engine, false);
        let counts = [50, 51, 53].map(|id| game.variables.get(id));
        assert!(!counts.contains(&0), "{counts:?}");
    }
    play(2000, "rpg2kv150", true);
    play(2003, "rpg2k3e", true);
}

/// Loops, branches, labels and calls inside each other. `variable` is for the counters.
fn block(n: &mut Numbers, indent: i32, commands: &mut Vec<EventCommand>, variable: &mut i32) {
    for _ in 0..n.between(1, 5) {
        let mut add = |code: i32, parameters: &[i32]| {
            commands.push(text_command(code, indent, "", parameters));
        };
        match n.below(if indent < 4 { 16 } else { 10 }) {
            0..=2 => {
                *variable += 1;
                commands.push(count_in(indent, *variable));
            }
            3 => add(C::WAIT, &[n.between(0, 2)]),
            // 2003: until the decision key
            4 => add(C::WAIT, &[n.between(0, 3), n.between(0, 1)]),
            5 => add(C::JUMP_TO_LABEL, &[n.between(1, 5)]),
            6 => add(C::LABEL, &[n.between(1, 5)]),
            7 if indent > 0 => add(C::BREAK_LOOP, &[]),
            8 if n.below(4) == 0 => add(C::END_EVENT_PROCESSING, &[]),
            9 if n.below(8) == 0 => add(C::ERASE_EVENT, &[]),
            7..=9 => add(C::CONTROL_VARS, &[0, 5, 5, 0, 3, 0, 3]),
            10 | 11 => {
                add(C::LOOP, &[]);
                block(n, indent + 1, commands, variable);
                commands.push(text_command(C::WAIT, indent + 1, "", &[0]));
                commands.push(text_command(C::END_LOOP, indent, "", &[]));
            }
            12..=14 => {
                add(C::CONTROL_VARS, &[0, 6, 6, 0, 3, 0, 4]);
                add(C::CONDITIONAL_BRANCH, &[1, 6, 0, 1, n.between(0, 5), 0]);
                block(n, indent + 1, commands, variable);
                if n.below(2) == 0 {
                    commands.push(text_command(C::ELSE_BRANCH, indent, "", &[]));
                    block(n, indent + 1, commands, variable);
                }
                commands.push(text_command(C::END_BRANCH, indent, "", &[]));
            }
            _ => match n.below(3) {
                0 => add(C::CALL_EVENT, &[0, n.between(0, 4)]),
                1 => add(C::CALL_EVENT, &[1, n.between(1, 9), n.between(0, 2)]),
                _ => add(C::CALL_EVENT, &[2, n.between(20, 23), 20]),
            },
        }
    }
}

/// Events with random structures. Some of them are damaged: single commands are missing, or
/// have another indent.
#[test]
fn flow() {
    for seed in 0..9 {
        let mut n = Numbers(seed + 100);
        let mut variable = 100;
        let mut list = |n: &mut Numbers| {
            let mut commands = Vec::new();
            block(n, 0, &mut commands, &mut variable);
            block(n, 0, &mut commands, &mut variable);
            if seed % 4 == 0 {
                for _ in 0..n.between(1, 3) {
                    let index = n.below(commands.len() as u32) as usize;
                    match n.below(3) {
                        0 => drop(commands.remove(index)),
                        // Below 0 the original writes to foreign memory
                        _ => {
                            let indent = &mut commands[index].indent;
                            *indent = (*indent + n.one_of(&[-1, 1, 2])).max(0);
                        }
                    }
                    commands.push(wait(0));
                }
            }
            commands
        };
        let (engine, ldb_id) = ENGINES[seed as usize % ENGINES.len()];
        let mut database = database();
        database.system.ldb_id = ldb_id;
        database.commonevents = (1..=3)
            .map(|id| {
                let trigger = [CommonEvent::TRIGGER_CALL, CommonEvent::TRIGGER_PARALLEL];
                common_event(id, trigger[id as usize % 2], 0, list(&mut n))
            })
            .collect();
        let mut events: Vec<Event> = (1..=6).map(|id| parallel(id, list(&mut n))).collect();
        // The end of a loop without a start: the event stands still
        let no_start = [count(90), count_in(1, 91), wait(1), count(92)];
        let mut no_start = no_start.to_vec();
        no_start.insert(2, text_command(C::END_LOOP, 1, "", &[]));
        events.push(parallel(8, no_start));
        let foreground = list(&mut n);
        events.push(event(7, 9, 9, EventPage::TRIGGER_AUTO_START, foreground));
        events[0].pages[0].event_commands = {
            let mut commands = set_variables(20, &[1, 3, 7, 88]);
            commands.append(&mut events[0].pages[0].event_commands);
            commands
        };
        compare_with_original(&Case {
            frames: 100,
            keys: |frame| Vec::from_iter((frame % 20 == 7).then_some(Button::Decision)),
            options: &["--engine", engine],
            ..Case::new(
                &format!("flow-{seed}-{engine}"),
                &database,
                vec![map_with(events)],
            )
        });
    }
}

/// Pictures on a map that a command pans, after a teleport to another map, one that was
/// erased by its flag, and one that is moved before it is shown.
#[test]
fn pictures_and_other_maps() {
    let database = database();
    let show = |id, fixed, flags: i32, layers: [i32; 2]| {
        let mut p = vec![
            id, 0, 200, 100, fixed, 100, 0, 0, 100, 100, 100, 100, 1, 3, 0,
        ];
        p.resize(27, 0);
        p.extend(layers);
        p.push(flags);
        text_command(C::SHOW_PICTURE, 0, "Tree", &p)
    };
    let move_ = |id, x, tenths| {
        let mut p = vec![id, 0, x, 50, 0, 150, 30, 0, 100, 0, 100, 100, 0, 0];
        p.extend([tenths, 0]);
        command(C::MOVE_PICTURE, &p)
    };
    let case = Case {
        frames: 260,
        ..Case::new("", &database, vec![map_of_size(30, 40, vec![])])
    };
    let games = in_engines(&ENGINES, "pictures-maps", &case, |_| {
        let commands = vec![
            move_(6, 20, 30),
            show(1, 1, 1, [7, 0]),
            show(2, 0, 0, [7, 0]),
            show(3, 1, 0, [0, 5]),
            show(4, 1, 2 | 16, [0, 0]),
            show(5, 0, 1 | 32 | 64, [3, 3]),
            move_(1, 90, 25),
            move_(3, 90, 25),
            command(C::PAN_SCREEN, &[2, 1, 5, 4, 0]),
            command(C::PAN_SCREEN, &[2, 2, 3, 3, 0]),
            wait(9),
            move_(4, 90, 90),
            command(C::TELEPORT, &[2, 15, 20, 0]),
            wait(5),
            command(C::PAN_SCREEN, &[2, 3, 5, 5, 1]),
            command(C::PAN_SCREEN, &[3, 0, 0, 5, 1]),
        ];
        vec![event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands)]
    });
    let is_shown = |game: &Game, id| !game.pictures.get(id).unwrap().data.name.is_empty();
    assert!(!is_shown(&games[0], 2) && is_shown(&games[5], 2));
}

/// The Maniac patch: positions of other points than the center. They need the size of the image
/// and of one frame of it.
#[test]
fn origins_of_pictures() {
    let mut database = database();
    for (engine, ldb_id) in [ENGINES[1], ENGINES[5]] {
        database.system.ldb_id = ldb_id;
        let mut commands = Vec::new();
        for origin in 0..=9 {
            for (id, name, columns, rows, frame) in [
                (1, "Tree", 0, 0, 0),
                (2, "Tree", 4, 3, 2),
                (3, "Tree", 4, 3, 40),
                (4, "", 0, 0, 0),
                (5, "missing", 2, 0, 1),
                (6, "Tree", 4, 3, 2),
                // Loses its image
                (6, "Tree", 4, 3, 40),
            ] {
                let mode = origin << 8;
                // Flips and blending too
                let mut p = vec![id + 10 * origin, mode, 100, 90, 0, 100, 0, 0, 100, 100, 100];
                p.extend([100, 3, 90, origin << 12 | id << 8, 4, 0, 0]);
                p.extend([0, 0, 16, 0, columns, rows, 0, frame, 0, 0, 0, 0, 0, 70]);
                commands.push(text_command(C::SHOW_PICTURE, 0, name, &p));
                commands.push(wait(0));
                let mut p = vec![id + 10 * origin, mode, 41, 33, 0, 100, 0, 5, 100, 100, 100];
                p.extend([
                    100,
                    3,
                    90,
                    5,
                    0,
                    (id << 4 | origin & 3) << 8,
                    0,
                    80,
                    0,
                    16,
                    0,
                ]);
                commands.push(command(C::MOVE_PICTURE, &p));
            }
        }
        commands.push(wait(4));
        // Variables for the ID and the time in frames, then ranges
        commands.extend(set_variables(1, &[3, 6, 12, 15]));
        let mut p = vec![1, 0, 7, 7, 0, 100, 0, 0, 1, 2, 3, 4, 1, 90, -8, 1];
        p.extend([0, 1 | 1 << 12, 80, 0, 0, 0]);
        commands.push(command(C::MOVE_PICTURE, &p));
        for p in [[3, 3, 4], [4, 4, 0], [11, 2, 13], [0, 5, 0]] {
            commands.push(command(C::ERASE_PICTURE, &p));
            commands.push(wait(1));
        }
        let game = compare_with_original(&Case {
            frames: 160,
            options: &["--engine", engine, "--patch-maniac"],
            files: vec![("Picture/Tree.png", files::png(47, 30))],
            ..Case::new(
                &format!("origins-{engine}"),
                &database,
                vec![map_with(vec![parallel(1, commands)])],
            )
        });
        assert!(game.pictures.count() > 90);
    }
}

/// Numbers that no editor writes, and places far away from the map
#[test]
fn far_numbers() {
    let database = database();
    let case = Case {
        frames: 10,
        ..Case::new("", &database, vec![])
    };
    let games = in_engines(&[ENGINES[0], ENGINES[5]], "far", &case, |_| {
        let mut commands = set_variables(1, &[9_999_999, 9_999_999]);
        commands.extend([
            command(C::CALL_EVENT, &[0, i32::MIN, 0]),
            command(C::CALL_EVENT, &[1, i32::MIN, 1]),
            command(C::STORE_TERRAIN_ID, &[1, 1, 2, 3]),
            command(C::STORE_TERRAIN_ID, &[0, 3, i32::MAX, 4]),
            command(C::STORE_EVENT_ID, &[1, 1, 2, 5]),
            count(6),
            wait(9),
        ]);
        vec![parallel(1, commands)]
    });
    for game in games {
        assert_eq!([3, 4, 5, 6].map(|id| game.variables.get(id)), [1, 1, 0, 1]);
    }
}

/// Options of a choice that no editor writes: they never run.
#[test]
fn choice_options_out_of_range() {
    let mut commands = vec![text_command(C::SHOW_CHOICE, 0, "Yes/No", &[0])];
    for (variable, option) in (1..).zip([256, -1, 0, 255, 1]) {
        commands.push(command(C::SHOW_CHOICE_OPTION, &[option]));
        commands.push(count_in(1, variable));
    }
    commands.extend([command(C::SHOW_CHOICE_END, &[]), wait(99)]);
    let database = database();
    let events = vec![event(1, 5, 5, EventPage::TRIGGER_AUTO_START, commands)];
    let game = compare_with_original(&Case {
        frames: 60,
        keys: |frame| Vec::from_iter((frame % 20 == 10).then_some(Button::Decision)),
        ..Case::new("choice-options", &database, vec![map_with(events)])
    });
    assert_eq!(
        [1, 2, 3, 4, 5].map(|id| game.variables.get(id)),
        [0, 0, 1, 1, 0]
    );
}

/// Events with the IDs of the party and the boat: with "this event" they find these.
#[test]
fn events_with_ids_of_characters() {
    let events = [(10001, 3), (10002, 4), (10005, 6)].map(|(id, x)| {
        let mut commands = vec![command(C::CHANGE_EVENT_LOCATION, &[10005, 0, x + 5, 9])];
        for (variable, value) in (1..).zip(0..4) {
            let variable = id % 10 * 10 + variable;
            commands.push(command(
                C::CONTROL_VARS,
                &[0, variable, variable, 0, 6, 10005, value],
            ));
        }
        commands.extend([
            command(C::FLASH_SPRITE, &[10005, 31, 0, 0, 31, 5, 0]),
            wait(99),
        ]);
        event(id, x, 5, EventPage::TRIGGER_PARALLEL, commands)
    });
    let database = database();
    let case = Case {
        frames: 30,
        ..Case::new("", &database, vec![])
    };
    let games = in_engines(&[ENGINES[0], ENGINES[5]], "ids", &case, |_| events.to_vec());
    for game in games {
        assert_eq!(game.variables.get(12), 8);
        assert_eq!(game.variables.get(52), 11);
    }
}
