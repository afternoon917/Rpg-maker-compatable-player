//! Languages: which texts the files of a language replace, compared with the original.

use super::interpreter::Numbers;
use super::scene_menu::{images, menu_case, menu_database, presses};
use super::*;
use crate::engine::game::Game;
use crate::engine::output::{Level, take_messages};
use crate::engine::program;
use crate::engine::scene_battle::testing::battle_database;
use crate::engine::translation::select_language;
use crate::files::{GameFiles, View};
use crate::lcf::{BattleCommands, MapInfo};
use crate::probe::play;

const ENGLISH: &[&str] = &["--language", "en"];

/// A file with these contexts, texts and translations
fn po(entries: &[(&str, &str, &str)]) -> Vec<u8> {
    let quoted = |text: &str| {
        let text = text.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{}\"\n", text.replace('\n', "\\n"))
    };
    let mut file = String::from("msgid \"\"\nmsgstr \"\"\n\"Language: en\\n\"\n\n");
    for (context, original, translation) in entries {
        if !context.is_empty() {
            file += &format!("msgctxt {}", quoted(context));
        }
        file += &format!("msgid {}msgstr {}\n", quoted(original), quoted(translation));
    }
    file.into_bytes()
}

/// Commands with few different texts, on few levels, in any order
fn commands(numbers: &mut Numbers) -> Vec<EventCommand> {
    // It waits here while the state is compared, which has the whole list
    let mut commands = vec![wait(100)];
    for _ in 0..numbers.between(3, 30) {
        let text = ["a", "b", "", "a\r\nb"][numbers.below(4) as usize];
        let (code, text, parameters) = match numbers.below(16) {
            0..4 => (EventCommand::SHOW_MESSAGE, text.into(), vec![]),
            4..8 => (EventCommand::SHOW_MESSAGE_2, text.into(), vec![]),
            8 => (EventCommand::SHOW_CHOICE, text.into(), vec![0]),
            9..12 => {
                let index = numbers.between(-1, 5);
                let parameters = if index < 0 { vec![] } else { vec![index] };
                (EventCommand::SHOW_CHOICE_OPTION, text.into(), parameters)
            }
            12 => (EventCommand::SHOW_CHOICE_END, text.into(), vec![]),
            13 => {
                let code = [
                    EventCommand::CHANGE_HERO_NAME,
                    EventCommand::CHANGE_HERO_TITLE,
                ];
                (code[numbers.below(2) as usize], text.into(), vec![1])
            }
            14 => {
                let parameters = vec![numbers.between(4, 5), 1, numbers.between(0, 1)];
                (EventCommand::CONDITIONAL_BRANCH, text.into(), parameters)
            }
            _ => {
                let code = EventCommand::MANIAC_SHOW_STRING_PICTURE;
                let start = ["\x01", "\x01", "\x02", ""][numbers.below(4) as usize];
                let end = ["", "\x01b\r\n", "\x02a", "\x03\x01"][numbers.below(4) as usize];
                (code, format!("{start}{text}{end}"), vec![])
            }
        };
        let indent = [0, 0, 0, 1, 2][numbers.below(5) as usize];
        commands.push(text_command(code, indent, &text, &parameters));
    }
    commands
}

/// Translations for most of the texts that such commands can have
fn dictionary(numbers: &mut Numbers) -> Vec<u8> {
    const WORDS: [&str; 7] = [
        "a",
        "b",
        "",
        "c",
        "d",
        "<easyrpg:new_page>",
        "<easyrpg:delete_page>",
    ];
    let mut entries = Vec::new();
    for lines in 1..=4 {
        for _ in 0..[3, 8, 12, 12][lines - 1] {
            let mut text = |count, words| {
                let words = (0..count).map(|_| WORDS[numbers.below(words) as usize]);
                words.collect::<Vec<_>>().join("\n")
            };
            let original = text(lines, 3);
            let translation = text(1 + entries.len() % 9, WORDS.len() as u32);
            entries.push((
                ["", "", "", "actors.name", "actors.title", "strpic"][entries.len() % 6],
                original,
                translation,
            ));
        }
    }
    for text in ["a", "b", "a\nb"] {
        for context in ["actors.name", "strpic"] {
            entries.push((context, text.into(), format!("{context} \u{e4}\"\\ {text}")));
        }
    }
    let entries: Vec<_> = entries
        .iter()
        .map(|(context, original, translation)| (*context, original.as_str(), translation.as_str()))
        .collect();
    po(&entries)
}

#[test]
fn random_commands() {
    for seed in 1..=60 {
        let mut numbers = Numbers(seed * 7919);
        let parallel = EventPage::TRIGGER_PARALLEL;
        let events = (1..=12).map(|id| event(id, id, 3, parallel, commands(&mut numbers)));
        let map = map_with(events.collect());
        let mut database = menu_database(2003);
        database.commonevents = (1..=12)
            .map(|id| {
                common_event(
                    id,
                    lcf::CommonEvent::TRIGGER_PARALLEL,
                    0,
                    commands(&mut numbers),
                )
            })
            .collect();
        let files = vec![
            ("LANGUAGE/en/map0001.PO", dictionary(&mut numbers)),
            ("LANGUAGE/en/RPG_RT.ldb.common.po", dictionary(&mut numbers)),
        ];
        compare_with_original(&Case {
            name: &format!("translated-commands-{seed}"),
            frames: 5,
            files,
            options: ENGLISH,
            ..Case::new("", &database, vec![map])
        });
    }
}

/// Files with all kinds of lines. Most have an error, whose text is compared too.
#[test]
fn random_files() {
    const LINES: [&str; 24] = [
        "msgid \"a\"",
        "msgid \"a\"",
        "msgid\"b\" \"c\"",
        "msgid \"\"",
        "msgid \"a\\n\"",
        "msgstr \"x\"",
        "msgstr \"y\"",
        "msgstr \"\"",
        "  msgstr \t\"z\\\\\\\"\" # rest",
        "msgctxt \"actors.name\"",
        "msgctxt \"\"",
        "\"b\"",
        "\"b\"  ",
        "",
        "",
        "",
        "\t",
        "# comment",
        "#~ msgid \"a\"",
        "msgid_plural \"a\"",
        "msgstr",
        "\"\\t\"",
        "\"open",
        "word \u{e4}",
    ];
    let mut database = menu_database(2000);
    let commands = |text: &str| {
        let messages = ["a", "b", "ab", "a\n", ""]
            .map(|text| text_command(EventCommand::SHOW_MESSAGE, 0, text, &[]));
        let names = ["a", "ab", text]
            .map(|text| text_command(EventCommand::CHANGE_HERO_NAME, 0, text, &[1]));
        [&[wait(100)][..], &messages, &names].concat()
    };
    database.commonevents = vec![common_event(
        1,
        lcf::CommonEvent::TRIGGER_PARALLEL,
        0,
        commands("b"),
    )];
    let mut errors = 0;
    for seed in 1..=150 {
        let mut numbers = Numbers(seed * 104_729);
        // Those at the end of the list are errors, or nearly always lead to one
        let kinds = [18, 20, 24][numbers.below(3) as usize];
        let end = ["\n", "\r\n", "\r"][numbers.below(3) as usize];
        let mut file =
            String::from(["msgid \"\"\nmsgstr \"\"\n", "", "\u{feff}"][numbers.below(3) as usize]);
        let mut last = 0;
        for _ in 0..numbers.between(2, 24) {
            // Mostly in an order that makes sense
            last = match (last, numbers.below(5)) {
                (0..5, 1..) => numbers.between(5, 8),
                (9 | 10, 1..) => numbers.between(0, 4),
                (5..9, 1..) => numbers.between(13, 15),
                _ => numbers.below(kinds) as i32,
            };
            file += LINES[last as usize];
            file += end;
        }
        if numbers.below(2) == 0 {
            file.pop();
        }
        let map = map_with(vec![event(
            1,
            5,
            5,
            EventPage::TRIGGER_PARALLEL,
            commands("a\n"),
        )]);
        let game = compare_with_original(&Case {
            name: &format!("translated-file-{seed}"),
            frames: 5,
            files: vec![
                ("Language/en/MAP0001.po", file.clone().into_bytes()),
                ("Language/en/rpg_rt.ldb.common.po", file.into_bytes()),
            ],
            options: ENGLISH,
            ..Case::new("", &database, vec![map])
        });
        errors += i32::from(game.report.error.is_some());
    }
    assert!((40..120).contains(&errors), "{errors}");
}

/// The texts of a map, of the map tree and of the database, contexts and other files, in windows
#[test]
fn texts_in_windows() {
    let mut database = menu_database(2003);
    let hero = database.actors[0].name.clone();
    let title = database.actors[0].title.clone();
    let menu = database.terms.gold.clone();
    let entries = [
        ("actors.name", hero.as_str(), "Name"),
        // Never asked for, see `rewrite_database`
        ("actors.1.name", hero.as_str(), "Number 1"),
        ("", hero.as_str(), "Without context"),
        ("", title.as_str(), "Title \u{e4}\u{f6}"),
        ("terms.gold", menu.as_str(), "Au"),
        ("system.name", title.as_str(), "Wrong"),
    ];
    database.commonevents = vec![common_event(1, lcf::CommonEvent::TRIGGER_CALL, 0, vec![])];
    let open = vec![
        text_command(EventCommand::SHOW_MESSAGE, 0, "Hello", &[]),
        command(EventCommand::OPEN_MAIN_MENU, &[]),
    ];
    for code in [
        "",
        "Code=ja_JP\n",
        "Code=ko_KR\nFont=Builtin\n",
        "Code=en_US\n",
    ] {
        let mut case = menu_case("translated-windows", &database, open.clone());
        let meta = format!("[Language]\nName=English\n{code}");
        case.files.extend([
            ("Language/en/Meta.ini", meta.into_bytes()),
            ("Language/en/RPG_RT.ldb.po", po(&entries)),
            (
                "Language/en/Map0001.po",
                po(&[("", "Hello", "Good\n\u{65e5}\u{672c}")]),
            ),
        ]);
        compare_with_original(&Case {
            frames: 200,
            keys: |frame| {
                presses(
                    frame - 60,
                    &[Button::Decision, Button::Down, Button::Decision],
                )
            },
            options: ENGLISH,
            ..case
        });
    }
}

/// Every eighth frame a button for the scene of languages, another list for each number
fn choose(frame: i32, number: u32) -> Vec<Button> {
    const BUTTONS: [Button; 10] = [
        Button::Decision,
        Button::Decision,
        Button::Decision,
        Button::Decision,
        Button::Down,
        Button::Down,
        Button::Down,
        Button::Up,
        Button::Cancel,
        Button::SettingsMenu,
    ];
    if frame < 60 || frame % 8 != 0 {
        return vec![];
    }
    let mut numbers = Numbers(frame as u32 * 31 + number * 7919);
    numbers.below(10);
    vec![BUTTONS[numbers.below(10) as usize]]
}

/// The scene of languages, opened by an event of a game with and without a title. Without one,
/// another language makes a title on top of the map.
#[test]
fn chosen_by_an_event() {
    const KEYS: [fn(i32) -> Vec<Button>; 6] = [
        |frame| choose(frame, 0),
        // Canceled at once
        |frame| match frame {
            0..100 => presses(frame - 40, &[Button::Cancel]),
            _ => choose(frame, 1),
        },
        |frame| choose(frame, 2),
        |frame| choose(frame, 3),
        |frame| choose(frame, 4),
        |frame| choose(frame, 5),
    ];
    let mut database = menu_database(2003);
    let hero = database.actors[0].name.clone();
    let hello = |variable_id| {
        let text = text_command(EventCommand::SHOW_MESSAGE, 0, "Hello", &[]);
        vec![text, count(variable_id), wait(3)]
    };
    let trigger = lcf::CommonEvent::TRIGGER_AUTOMATIC;
    database.commonevents = vec![common_event(1, trigger, 1, hello(1))];
    let mut commands = vec![command(EventCommand::OPEN_SAVE_MENU, &[207])];
    commands.extend(hello(2));
    commands.push(command(EventCommand::CONTROL_SWITCHES, &[0, 1, 1, 2]));
    let map = map_with(vec![event(
        1,
        5,
        5,
        EventPage::TRIGGER_AUTO_START,
        commands,
    )]);
    let translation = po(&[("", "Hello", "Good day"), ("", &hero, "Name")]);
    let mut files = images();
    let system = files[0].1.clone();
    files.extend([
        ("Language/en/Map0001.po", translation.clone()),
        ("Language/en/RPG_RT.ldb.common.po", translation.clone()),
        ("Language/en/RPG_RT.ldb.po", translation),
        ("Language/fr/Meta.ini", b"[Language]\nTerm=Langue".to_vec()),
        ("Language/fr/FaceSet/faces.png", system),
    ]);
    for (number, keys) in KEYS.into_iter().enumerate() {
        compare_with_original(&Case {
            title: number % 2 == 0,
            frames: 700,
            pixels: Some(2),
            files: files.clone(),
            keys,
            config: Some("[Player]\nStartupLangSelect=never\n"),
            ..Case::new(&format!("language-{number}"), &database, vec![map.clone()])
        });
    }
}

/// The player chooses another language while a message is written, whose page keeps its font. But
/// simplified Chinese gets its own glyphs at once, also behind a font of the game.
#[test]
fn chosen_during_a_message() {
    const KEYS: [Button; 10] = [
        Button::SettingsMenu,
        Button::Down,
        Button::Down,
        Button::Down,
        Button::Decision,
        Button::Down,
        Button::Down,
        Button::Decision,
        Button::Cancel,
        Button::Cancel,
    ];
    fn keys(frame: i32) -> Vec<Button> {
        let number = usize::try_from(frame / 20 - 5).unwrap_or(usize::MAX);
        let key = KEYS.get(number).filter(|_| frame % 20 == 0);
        key.into_iter().copied().collect()
    }
    let database = menu_database(2003);
    let text = text_command(EventCommand::SHOW_MESSAGE, 0, "Hello", &[]);
    let start = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 5, 5, start, vec![text])]);
    let doors = "\u{6249}a\u{6249}\u{6238}b".repeat(8);
    let text = format!("\\s[9]{doors}\n\\s[9]{doors}");
    let files = [
        ("Language/ja/Map0001.po", po(&[("", "Hello", &text)])),
        ("Language/ja/Meta.ini", b"[Language]\nCode=ja_JP".to_vec()),
        ("Language/zh/Meta.ini", b"[Language]\nCode=zh_CN".to_vec()),
        ("System/system.png", images()[0].1.clone()),
    ];
    let fonts = [
        ("Font/Font.bdf", super::fonts::dots()),
        ("Language/zh/Font/Font.bdf", super::fonts::dots()),
    ];
    for fonts in [&fonts[..0], &fonts[..1], &fonts[..]] {
        let game = compare_with_original(&Case {
            frames: 600,
            pixels: Some(2),
            files: [&files[..], fonts].concat(),
            options: &["--language", "ja"],
            keys,
            ..Case::new("language-message", &database, vec![map.clone()])
        });
        let language = game.env.language.as_ref().map(|chosen| &*chosen.folder);
        assert_eq!(language, Some("zh"));
    }
}

/// A saved game with the texts of a language, loaded with and without it
#[test]
fn saved_games() {
    let database = menu_database(2000);
    let name = text_command(EventCommand::CHANGE_HERO_NAME, 0, "\u{e4}", &[1]);
    let commands = vec![name, wait(5), wait(100)];
    let map = map_with(vec![event(1, 5, 5, EventPage::TRIGGER_PARALLEL, commands)]);
    let translation = po(&[
        ("", "\u{e4}", "?"),
        ("actors.name", "\u{e4}", "\u{65e5}\u{672c}"),
    ]);
    let case = Case {
        frames: 200,
        files: vec![("Language/en/Map0001.po", translation)],
        options: ENGLISH,
        ..Case::new("translated-saves", &database, vec![map])
    };
    let save = save_at(&case, &[90]).remove(0);
    for options in [ENGLISH, &[]] {
        let game = compare_with_original(&Case {
            load: Some(save.clone()),
            pixels: Some(91),
            options,
            ..case.clone()
        });
        let actor = game.actors.get(1).unwrap();
        assert_eq!(actor.name(&game.env), "\u{65e5}\u{672c}");
    }
}

/// A game with the folders `en` and `TEST` for languages, in the middle of its first map
fn game_with_languages(folder: &TestFolder, database: &Database) -> Game {
    let mut tree = tree();
    tree.maps.push(MapInfo {
        id: 1,
        name: "a".into(),
        ..Default::default()
    });
    let files = vec![
        ("Language/en/x.po", vec![]),
        ("Language/TEST/RPG_RT.lmt.po", po(&[("", "a", "b")])),
        ("Language/file.po", vec![]),
    ];
    let case = Case {
        files,
        tree,
        ..Case::new("", database, vec![map_with(vec![])])
    };
    write_game(&folder.0, &case);
    let path = folder.0.to_str().unwrap().to_owned();
    let arguments = ["--project-path".into(), path, "--new-game".into()];
    let mut game = play::load(&arguments).unwrap_or_else(|(_, error)| panic!("{error}"));
    for _ in 0..200 {
        assert_eq!(program::main_loop(&mut game), program::Frame::Done);
    }
    take_messages();
    game
}

/// The original ends when the name has another case than the folder.
#[test]
fn names_of_languages() {
    let folder = TestFolder::new("names-of-languages");
    let mut game = game_with_languages(&folder, &database());
    let map_name = |game: &Game| game.env.tree.maps.last().unwrap().name.clone();
    let warnings = || {
        let messages = take_messages().into_iter();
        let warnings = messages.filter(|message| message.level == Level::Warning);
        warnings.map(|message| message.text).collect::<Vec<_>>()
    };
    select_language(&mut game, "test");
    assert_eq!(game.env.language.as_ref().unwrap().folder, "TEST");
    assert_eq!((map_name(&game), warnings()), ("b".into(), vec![]));
    // Nothing changes for a language that is not there
    for name in ["none", "file.po", "..", "en/", "../Language/en"] {
        select_language(&mut game, name);
        assert_eq!(
            warnings(),
            [format!("Translation for '{name}' does not appear to exist")]
        );
        assert_eq!(map_name(&game), "b");
    }
    select_language(&mut game, "");
    assert_eq!(game.env.language, None);
    assert_eq!((map_name(&game), warnings()), ("a".into(), vec![]));

    game.files = GameFiles::new(View::disk(None));
    select_language(&mut game, "en");
    let warning = "Cannot load translation. 'Language' folder does not exist";
    assert_eq!(warnings(), [warning]);
    assert_eq!(game.report.error, None);
    select_language(&mut game, "");
    assert_eq!(
        game.report.error.as_deref(),
        Some("Error loading RPG_RT.ldb")
    );
}

/// The original uses freed memory in the next frame.
#[test]
fn another_language_in_a_battle() {
    let folder = TestFolder::new("language-in-a-battle");
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let mut game = game_with_languages(&folder, &database);
    let args = crate::engine::scene_battle::BattleArgs {
        troop_id: 1,
        ..Default::default()
    };
    crate::engine::scene_battle::create(&mut game, args);
    for frame in 0..1500 {
        if frame % 50 == 30 {
            select_language(&mut game, ["TEST", "en", ""][frame / 50 % 3]);
        }
        game.input.held = match frame % 8 {
            0 => vec![Button::Decision],
            _ => vec![],
        };
        assert_eq!(program::main_loop(&mut game), program::Frame::Done);
    }
}
