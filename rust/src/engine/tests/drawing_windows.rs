//! Windows, messages, title, logo, timers and warnings on the screen.

use super::messages::{choices, line, message};
use super::*;
use crate::engine::testing::Image;
use crate::lcf::{Actor, BattleCommands, Item, Learning};

/// An image without two equal areas. A third of the pixels is transparent.
pub(super) fn noise(width: usize, height: usize, seed: usize) -> Image {
    let palette: Vec<[u8; 3]> = (0..64_u8)
        .map(|index| [index * 4 + 3, 255 - index * 3, index.wrapping_mul(37)])
        .collect();
    Image::new(width, height, &palette, |x, y| {
        let hash = (x * 7919 + y * 104_729 + seed).wrapping_mul(2_654_435_761) >> 7;
        if hash.is_multiple_of(3) {
            0
        } else {
            hash / 3 % 64
        }
    })
}

fn system_image() -> (&'static str, Vec<u8>) {
    ("System/system.png", noise(160, 80, 1).png())
}

/// A picture that is visible through windows
fn behind() -> (&'static str, Vec<u8>) {
    ("Picture/behind.png", noise(320, 240, 11).png())
}

fn faces() -> (&'static str, Vec<u8>) {
    ("FaceSet/faces.png", noise(192, 192, 2).png())
}

fn database_with_system(ldb_id: i32) -> Database {
    let mut database = database_of(ldb_id);
    database.system.system_name = "system".into();
    database
}

/// Transparent, position, prevent overlap, continue events
fn options(transparent: i32, position: i32, prevent_overlap: i32) -> EventCommand {
    let parameters = [transparent, position, prevent_overlap, 0];
    command(EventCommand::MESSAGE_OPTIONS, &parameters)
}

/// In the middle of the screen
fn picture(id: i32, name: &str) -> EventCommand {
    let mut parameters = [0; 14];
    parameters[..6].copy_from_slice(&[id, 0, 160, 120, 0, 100]);
    parameters[7..12].fill(100);
    text_command(EventCommand::SHOW_PICTURE, 0, name, &parameters)
}

/// The player sees it from the first frame on.
fn case<'a>(name: &'a str, database: &'a Database, mut commands: Vec<EventCommand>) -> Case<'a> {
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let start = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 8, 3, start, commands)]);
    Case {
        pixels: Some(2),
        frames: 600,
        keys: taps,
        files: vec![system_image(), faces()],
        ..Case::new(name, database, vec![map])
    }
}

fn face(index: i32, right: i32, flip: i32) -> EventCommand {
    let parameters = [index, right, flip];
    text_command(EventCommand::CHANGE_FACE_GRAPHIC, 0, "faces", &parameters)
}

/// Plays one of `case` to the last command.
fn play(case: &Case) {
    let game = compare_with_original(case);
    let is_over = !game.map.events[0].data.base.active;
    assert!(is_over, "{}: too few frames", case.name);
}

/// The three places and transparent messages with and without a face, and the texts next to it
#[test]
fn messages_with_faces() {
    for ldb_id in [2000, 2003] {
        let database = database_with_system(ldb_id);
        let mut list = Vec::new();
        for (position, transparent) in [(0, 0), (1, 1), (2, 0), (0, 1)] {
            list.push(options(transparent, position, 0));
            list.push(message(
                "\\>\\c[1]Hello\\c[3] there$A\\_$b\\_\\c[25]\u{e4}!",
            ));
            list.push(line("\\c[19]second\\c[4] line"));
            list.push(line("  \\>third\\< one"));
            list.push(face(position * 3 + 1, position % 2, transparent));
        }
        play(&case("faces", &database, list));
    }
}

/// Windows of RPG Maker 2003 can be transparent. Whether they are depends on the kind of the
/// battles too.
#[test]
fn transparent_windows() {
    let mut database = database_with_system(2003);
    database.battlecommands.transparency = BattleCommands::TRANSPARENCY_TRANSPARENT;
    for (engine, battle_type) in [
        ("rpg2k3", BattleCommands::BATTLE_TYPE_TRADITIONAL),
        ("rpg2k3", BattleCommands::BATTLE_TYPE_ALTERNATIVE),
        ("rpg2k3e", BattleCommands::BATTLE_TYPE_TRADITIONAL),
    ] {
        database.battlecommands.battle_type = battle_type;
        let mut list = vec![picture(1, "behind")];
        list.extend([options(0, 0, 0), message("How \\$ much?")]);
        list.extend(choices(0));
        list.extend([options(1, 2, 0), message("\\$And now?")]);
        list.extend(choices(0));
        play(&Case {
            frames: 300,
            options: &["--engine", engine],
            files: vec![system_image(), behind()],
            ..case("transparent", &database, list)
        });
    }
}

/// Choices at each line and next to faces. Those that are not possible are gray.
#[test]
fn choices_with_cursors() {
    let mut database = database_with_system(2000);
    database.terms.inn_a_greeting_1 = "It is ".into();
    database.terms.inn_a_greeting_2 = " for".into();
    database.terms.inn_a_greeting_3 = "a \\c[2]night".into();
    database.terms.inn_a_accept = "Stay".into();
    database.terms.inn_a_cancel = "Go on".into();
    let inn = |price| {
        [
            command(EventCommand::SHOW_INN, &[0, price, 0]),
            command(EventCommand::WAIT, &[2]),
        ]
    };
    let mut list = inn(10).to_vec();
    for text in [None, Some("\\c[4]One"), Some("Two\\c[3]")] {
        list.extend(text.map(message));
        list.extend(choices(5));
        list.push(face(5, i32::from(text.is_some()), 1));
    }
    list.push(command(EventCommand::CHANGE_GOLD, &[0, 0, 50]));
    list.extend(inn(20));
    play(&Case {
        frames: 900,
        ..case("choices-drawn", &database, list)
    });
}

/// The place of such a face in the picture is beyond the numbers
#[test]
fn faces_that_do_not_exist() {
    let numbers = [16, -1, -17, i32::MAX, i32::MIN];
    let list = numbers.map(|number| [face(number, 0, number & 1), message("Nobody\\^")]);
    let database = database_with_system(2003);
    play(&case("far-faces", &database, list.concat()));
}

#[test]
fn number_input() {
    let input = |digits, variable| command(EventCommand::INPUT_NUMBER, &[digits, variable]);
    let list = vec![
        set_variable(1, 123_456),
        options(0, 1, 0),
        input(6, 1),
        message("How many?"),
        line("\\c[2]Or else"),
        input(1, 2),
        face(2, 0, 0),
        message("Again"),
        input(4, 1),
        face(2, 1, 0),
        options(1, 2, 0),
        input(3, 1),
    ];
    let database = database_with_system(2003);
    play(&case("number-drawn", &database, list));
}

/// The page of a new level ends with a line without a text.
#[test]
fn skill_without_a_name() {
    for (ldb_id, name) in [(2000, ""), (2003, ""), (2003, "\u{1}")] {
        let mut database = database_with_system(ldb_id);
        database.system.party = vec![1];
        database.skills = vec![lcf::Skill {
            id: 1,
            name: name.into(),
            ..Default::default()
        }];
        let skill = Learning {
            level: 3,
            skill_id: 1,
            ..Default::default()
        };
        database.actors = vec![Actor {
            id: 1,
            final_level: 50,
            skills: vec![skill],
            ..Default::default()
        }];
        let level = command(EventCommand::CHANGE_LEVEL, &[0, 0, 0, 0, 4, 1]);
        let list = vec![level, message("Next")];
        play(&case("level-up", &database, list));
    }
}

/// The window goes where it does not hide the player.
#[test]
fn messages_beside_the_player() {
    let database = database_with_system(2000);
    for y in [6, 7, 9, 10] {
        let list = (0..3).flat_map(|at| [options(0, at, 1), message("\\>?\\$")]);
        let mut case = Case {
            frames: 250,
            ..case("beside", &database, list.collect())
        };
        case.tree.start.party_y = y;
        play(&case);
    }
}

/// The background is stretched or tiled. Another system graphic counts at once, also for the
/// window that is open, but its text stays as it was.
#[test]
fn other_system_graphics() {
    let graphic = |name, stretch, font| {
        text_command(
            EventCommand::CHANGE_SYSTEM_GRAPHICS,
            0,
            name,
            &[stretch, font],
        )
    };
    let talk = vec![message("Hello\\$\\| there"), line("second")];
    let changes = vec![
        wait(8),
        graphic("other", 1, 1),
        wait(8),
        graphic("system", 1, 0),
        wait(13),
        graphic("small", 0, 1),
        wait(13),
        graphic("missing", 1, 0),
        wait(13),
        graphic("system", 0, 0),
        wait(5),
        graphic("system", 1, 0),
    ];
    let mut database = database_with_system(2003);
    let small = Image::new(100, 60, &noise(1, 1, 0).palette, |x, y| (x + y) % 64);
    for (stretch, system_name) in [(0, "system"), (1, "system"), (0, "")] {
        database.system.message_stretch = stretch;
        database.system.system_name = system_name.into();
        let events = vec![
            event(1, 8, 3, EventPage::TRIGGER_AUTO_START, talk.clone()),
            event(2, 8, 3, EventPage::TRIGGER_PARALLEL, changes.clone()),
        ];
        compare_with_original(&Case {
            maps: vec![map_with(events)],
            files: vec![
                system_image(),
                ("System/other.png", noise(160, 80, 77).png()),
                ("System/small.png", small.png()),
            ],
            // Long enough for all changes, and for the arrow of the pause to blink
            keys: |frame| match frame {
                530 => vec![Button::Decision],
                _ => vec![],
            },
            ..case("graphics", &database, vec![])
        });
    }
}

#[test]
fn timers() {
    // Operation, value, visible, battle, which one
    let timer = |list: [i32; 5]| {
        let parameters = [list[0], 0, list[1], list[2], list[3], list[4]];
        command(EventCommand::TIMER_OPERATION, &parameters)
    };
    let list = vec![
        picture(1, "behind"),
        timer([0, 5 * 60 + 2, 0, 0, 0]),
        timer([1, 0, 1, 0, 0]),
        wait(20),
        options(0, 0, 0),
        message("At the top"),
        timer([0, 62 * 60 + 1, 0, 0, 1]),
        timer([1, 0, 1, 0, 1]),
        options(0, 2, 0),
        message("At the bottom"),
        timer([1, 0, 0, 1, 0]),
        wait(10),
        timer([2, 0, 0, 0, 1]),
        wait(10),
    ];
    let mut database = database_with_system(2003);
    for system_name in ["system", ""] {
        database.system.system_name = system_name.into();
        play(&Case {
            frames: 400,
            files: vec![system_image(), behind()],
            ..case("timers", &database, list.clone())
        });
    }
}

/// The logo has the version. Then the title of all engines, with a saved game and without
#[test]
fn logo_and_title() {
    let mut database = database_with_system(2003);
    database.system.title_name = "title".into();
    database.terms.new_game = "New game".into();
    database.terms.load_game = "Load a game".into();
    database.terms.exit_game = String::new();
    database.battlecommands.transparency = BattleCommands::TRANSPARENCY_TRANSPARENT;
    let title = || ("Title/title.png", noise(320, 240, 5).png());
    let map = map_with(vec![]);
    let keys = |frame| match frame {
        90 | 100 | 105 => vec![Button::Down],
        110 => vec![Button::Up],
        130 => vec![Button::Decision],
        _ => vec![],
    };
    for (engine, option, files) in [
        ("rpg2k", "--no-rtp", vec![system_image(), title()]),
        ("rpg2k3", "--no-rtp", vec![title(), ("Save01.lsd", vec![])]),
        ("rpg2k3e", "--no-rtp", vec![system_image(), title()]),
        ("rpg2k3e", "--hide-title", vec![system_image(), title()]),
        ("rpg2k3", "--no-rtp", vec![system_image()]),
    ] {
        compare_with_original(&Case {
            pixels: Some(0),
            title: true,
            frames: 200,
            keys,
            files,
            options: &["--engine", engine, option],
            ..Case::new("title-drawn", &database, vec![map.clone()])
        });
    }
}

/// Logos of the game come after the one of EasyRPG. A damaged one shows nothing.
#[test]
fn logos_of_the_game() {
    let database = database_with_system(2003);
    compare_with_original(&Case {
        pixels: Some(0),
        title: true,
        frames: 300,
        files: vec![
            system_image(),
            ("Logo/LOGO1.png", noise(320, 240, 6).png()),
            ("Logo/logo2.bmp", noise(100, 300, 7).bmp()),
            ("Logo/logo3.png", vec![1, 2, 3, 4, 5]),
        ],
        ..Case::new("logos", &database, vec![map_with(vec![])])
    });
}

/// More languages than fit into the window, with their names and descriptions
#[test]
fn list_of_languages() {
    let mut database = database_with_system(2003);
    database.system.title_name = "title".into();
    let names: Vec<_> = ["default", "de", "x"].map(String::from).into();
    let names = names.into_iter().chain((0..10).map(|at| format!("l{at}")));
    let files: Vec<_> = { names }
        .map(|name| {
            let meta = match name.as_str() {
                "x" => String::new(),
                _ => format!("[Language]\nName=My {name}\nDescription={name}  is  a language"),
            };
            (format!("Language/{name}/Meta.ini"), meta.into_bytes())
        })
        .collect();
    let files = files
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()));
    compare_with_original(&Case {
        pixels: Some(0),
        title: true,
        // The title at the end calls it "Language"
        frames: 440,
        keys: |frame| match frame {
            100..200 | 300..320 => vec![Button::Down],
            220 | 260..300 => vec![Button::Up],
            430 => vec![Button::Down],
            340 => vec![Button::Cancel],
            _ => vec![],
        },
        files: files.chain([system_image()]).collect(),
        ..Case::new("languages-drawn", &database, vec![map_with(vec![])])
    });
}

/// They stay for a while and are counted when they come again. Long ones have several lines.
#[test]
fn warnings_on_the_screen() {
    // An enemy without a battle: the same text again and again, also after it was gone
    let enemy = command(EventCommand::CONTROL_VARS, &[0, 1, 1, 0, 8, 2, 0]);
    let mut list = Vec::new();
    for tenths in [1, 24, 30, 3] {
        list.extend([enemy.clone(), wait(tenths)]);
    }
    list.extend([picture(1, "one"), wait(1), picture(1, "one")]);
    list.extend([wait(14), picture(2, "one"), wait(35), picture(1, "two")]);
    list.push(picture(3, &"a rather long name of a picture ".repeat(4)));
    list.push(wait(3));
    for index in 0..11 {
        list.extend([picture(1, &format!("p{index}")), wait(1)]);
    }
    list.push(picture(1, "p10"));
    let mut database = database_with_system(2003);
    // Not a warning at the start, but a command that does the same gives one
    let skill_id = 999;
    let skill = Learning {
        level: 1,
        skill_id,
        ..Default::default()
    };
    database.actors = vec![Actor {
        id: 1,
        skills: vec![skill],
        ..Default::default()
    }];
    list.push(command(
        EventCommand::CHANGE_SKILLS,
        &[1, 1, 0, 0, skill_id],
    ));
    list.push(wait(20));
    for system_name in ["system", "missing"] {
        database.system.system_name = system_name.into();
        play(&Case {
            frames: 1200,
            files: vec![system_image(), ("Picture/p3.png", b"GIF89a".to_vec())],
            ..case("warnings", &database, list.clone())
        });
    }
}

/// The actors of the database are made before the logo and once more in it, but the player sees
/// what is wrong with them once. What the setup writes comes before that.
#[test]
fn warnings_of_the_database() {
    let mut database = database_with_system(2003);
    // Armor that inflicts a state which is not there
    database.items = vec![Item {
        id: 1,
        r#type: Item::TYPE_ARMOR,
        reverse_state_effect: true,
        state_set: vec![false; 2].into_iter().chain([true]).collect(),
        ..Default::default()
    }];
    let mut actor = Actor {
        id: 1,
        ..Default::default()
    };
    actor.initial_equipment.armor_id = 1;
    database.actors = vec![actor];
    compare_with_original(&Case {
        frames: 90,
        title: true,
        pixels: Some(1),
        files: vec![system_image()],
        options: &["--engine", "none"],
        ..Case::new("warnings-start", &database, vec![map_with(vec![])])
    });
}

/// An event without a wait: thousands of warnings in each frame
#[test]
fn endless_warnings() {
    let database = database_with_system(2003);
    let warn = |id| text_command(EventCommand::CHANGE_HERO_NAME, 1, "x", &[id]);
    for commands in [vec![warn(99)], vec![warn(98), warn(99)]] {
        let mut list = vec![command(EventCommand::LOOP, &[])];
        list.extend(commands);
        list.push(command(EventCommand::END_LOOP, &[]));
        let map = map_with(vec![event(1, 8, 3, EventPage::TRIGGER_PARALLEL, list)]);
        compare_with_original(&Case {
            frames: 20,
            maps: vec![map],
            ..case("endless", &database, vec![])
        });
    }
}

/// Files that are no sounds
#[test]
fn warnings_about_sounds() {
    let play_sound = |name, volume| {
        let parameters = [volume, 100, 50];
        text_command(EventCommand::PLAY_SOUND, 0, name, &parameters)
    };
    let mut list = Vec::new();
    for name in [
        "fine",
        "text",
        "fine",
        "text",
        "(OFF)",
        "",
        "empty",
        "(missing)",
    ] {
        list.extend([play_sound(name, 50), wait(2)]);
    }
    list.extend([play_sound("missing", 100), play_sound("silent", 0)]);
    list.extend([play_sound("short", 100), wait(5)]);
    let mut wav = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    wav.extend(b"\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x04\0\0\0\x80\x90\x80\x70");
    let database = database_with_system(2003);
    play(&Case {
        files: vec![
            system_image(),
            ("Sound/fine.wav", wav),
            ("Sound/text.wav", b"[execute]".to_vec()),
            ("Sound/empty.wav", Vec::new()),
            ("Sound/short.wav", b"RIF".to_vec()),
            ("Sound/silent.wav", b"[execute]".to_vec()),
        ],
        ..case("sounds", &database, list)
    });
}

/// The window that counts down while RESET is held
#[test]
fn restart() {
    for ldb_id in [2000, 2003] {
        let database = database_with_system(ldb_id);
        let graphic = text_command(EventCommand::CHANGE_SYSTEM_GRAPHICS, 0, "other", &[1, 1]);
        let mut list = vec![options(0, 1, 0), message("Hello"), graphic, wait(5)];
        list.push(message("there"));
        let game = compare_with_original(&Case {
            title: true,
            keys: |frame| match frame {
                150 | 250 => vec![Button::Decision],
                160..200 | 220..260 | 300..430 => vec![Button::Reset],
                _ => vec![],
            },
            files: vec![
                system_image(),
                ("System/other.png", noise(160, 80, 9).png()),
            ],
            ..case("restart", &database, list)
        });
        assert!(!game.scenes.restart_title, "it is not the title");
    }
}
