//! String variables, JSON texts and messages of the patches, compared with the original.

use super::interpreter::Numbers;
use super::messages::{line, message};
use super::scene_menu::{images, menu_case, menu_database, presses};
use super::*;
use crate::engine::game::Game;
use crate::engine::interpreter::try_command;
use crate::engine::scene_battle::testing::{Start, battle, battle_database, fight};
use crate::engine::variables::Op;
use crate::lcf::{
    Actor, BattleCommands, BattlerAnimation, Class, Enemy, Item, Skill, State, Troop,
};
use crate::text::Encoding;

const MANIAC: &[&str] = &["--patch-maniac", "1"];
const BOTH: &[&str] = &["--patch-maniac", "1", "--patch-easyrpg"];

/// `Control strings`. `modes` are for the numbers of the strings and for up to four arguments.
fn control(
    text: &str,
    modes: [i32; 5],
    [first, last]: [i32; 2],
    [operation, function, flags]: [i32; 3],
    args: [i32; 4],
) -> EventCommand {
    let modes = (0..).zip(modes).map(|(index, mode)| mode << (4 * index));
    let operation = operation | function << 8 | flags << 16;
    let mut parameters = vec![modes.sum(), first, last, operation];
    parameters.extend(args);
    text_command(EventCommand::MANIAC_CONTROL_STRINGS, 0, text, &parameters)
}

/// `t[id] = text`
fn set(id: i32, text: &str) -> EventCommand {
    control(text, [0; 5], [id, id], [0, 0, 0], [0; 4])
}

const EXTRACT: i32 = 4;
const HEX: i32 = 2;
const ONLY_FIRST: i32 = 8;

fn names() -> Database {
    fn name(what: &str, number: i32) -> String {
        format!("{what} {number}")
    }
    macro_rules! list {
        ($type:ident, $count:expr) => {
            (1..=$count)
                .map(|id| $type {
                    id,
                    name: name(stringify!($type), id),
                    ..Default::default()
                })
                .collect()
        };
    }
    let mut database = database();
    database.actors = list!(Actor, 4);
    for actor in &mut database.actors {
        actor.title = name("Title", actor.id);
    }
    database.system.party = vec![2, 3];
    database.skills = list!(Skill, 3);
    database.skills[1].description = "A skill".into();
    database.items = list!(Item, 3);
    database.items[2].description = "An item\u{e9}".into();
    database.enemies = list!(Enemy, 2);
    database.troops = list!(Troop, 2);
    database.states = list!(State, 2);
    database.classes = list!(Class, 2);
    database.battleranimations = list!(BattlerAnimation, 2);
    database.terrains[0].name = "Grass".into();
    database.chipsets[0].name = "Tiles".into();
    for id in 1..=3 {
        database.switches.push(lcf::Switch {
            id,
            name: name("Switch", id),
        });
        database.variables.push(lcf::Variable {
            id,
            name: name("Variable", id),
        });
    }
    let mut common = common_event(1, CommonEvent::TRIGGER_CALL, 0, Vec::new());
    common.name = "Common".into();
    database.commonevents = vec![common];
    database
}

/// Runs the commands once, one in each frame.
fn case<'a>(
    name: &'a str,
    database: &'a Database,
    options: &'a [&'a str],
    commands: Vec<EventCommand>,
) -> Case<'a> {
    let frames = commands.len() as i32 * 2 + 40;
    let one_by_one = commands.into_iter().flat_map(|command| [command, wait(0)]);
    let mut commands: Vec<_> = one_by_one.collect();
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let mut event = event(1, 8, 3, EventPage::TRIGGER_PARALLEL, commands);
    event.name = "Event".into();
    Case {
        frames,
        options,
        ..Case::new(name, database, vec![map_with(vec![event])])
    }
}

/// Variables 1 to 4 and strings for messages. The fourth one contains itself.
fn values_for_messages() -> Vec<EventCommand> {
    let numbers = [(1, 2), (2, 14), (3, 1), (4, -3)];
    let mut commands = Vec::from(numbers.map(|(id, value)| set_variable(id, value)));
    let texts = [
        "one \\V[1]",
        "\\T[1]+$[4]",
        "1",
        "4\\T[4]",
        "a\nb",
        "\\C[2]x",
        "\\N[1]",
    ];
    commands.extend((1..).zip(texts).map(|(id, text)| set(id, text)));
    commands
}

fn strings<const N: usize>(game: &Game, ids: [i32; N]) -> [&str; N] {
    ids.map(|id| game.strings.get(id))
}

#[test]
fn texts_are_made() {
    let database = names();
    let single = |id| [id, id];
    let commands = vec![
        set_variable(1, 3),
        set_variable(2, -26),
        command(EventCommand::CONTROL_SWITCHES, &[0, 2, 2, 0]),
        set(1, "Text"),
        control("", [0, 1, 1, 0, 0], single(2), [0, 0, 0], [1, 1, 0, 0]),
        control("ab", [0, 0, 0, 0, 0], single(3), [0, 0, 0], [0, 5, 0, 0]),
        control("ab", [0, 0, 0, 0, 0], single(4), [0, 0, 0], [0, -5, 0, 0]),
        control("", [0, 1, 0, 0, 0], single(5), [0, 1, 0], [2, 6, 0, 0]),
        control("", [0, 0, 0, 0, 0], single(6), [0, 2, 0], [2, 4, 0, 0]),
        control("", [0, 0, 0, 0, 0], single(7), [0, 2, 0], [3, 0, 0, 0]),
        // Three texts one after the other, and one of a string
        control(
            "abcdef",
            [0, 0, 1, 0, 0],
            single(8),
            [0, 6, 0],
            [2, 1, 3, 0],
        ),
        control(
            "abcdef",
            [0, 0, 0, 0, 0],
            single(9),
            [0, 7, 0],
            [2, 1, 4, 0],
        ),
        control(
            "aXbXXc",
            [0, 0, 0, 0, 0],
            single(10),
            [0, 8, 0],
            [4, 1, 1, 0],
        ),
        control(
            "abcdef",
            [0, 0, 0, 0, 0],
            single(11),
            [0, 9, 0],
            [0, -4, 2, 0],
        ),
        control(", ", [0, 0, 0, 0, 0], single(12), [0, 10, 0], [0, 1, 4, 0]),
        control(", ", [0, 0, 2, 0, 0], single(13), [0, 10, 0], [0, 1, 3, 0]),
        control(
            "abcdef",
            [0, 0, 0, 0, 0],
            single(14),
            [0, 13, 0],
            [0, 1, 3, 0],
        ),
        control(
            "a1b22c[0-9]+<$&>",
            [0, 0, 0, 0, 0],
            single(15),
            [0, 14, 0],
            [6, 6, 4, 0],
        ),
        control(
            "a1b22c[0-9]+<$&>",
            [0, 0, 0, 0, 0],
            single(16),
            [0, 14, ONLY_FIRST],
            [6, 6, 4, 0],
        ),
        // `Cat`
        control("+", [0, 0, 0, 0, 0], single(16), [1, 0, EXTRACT], [0; 4]),
        control(
            r"\N[1]\n[0]\V[2]\v[\v[1]]\S[2]\s[3]\T[1]\t[99]\C[1]\\V[1]",
            [0; 5],
            single(17),
            [0, 0, EXTRACT],
            [0; 4],
        ),
        control(
            r"\V[1]\V[2]",
            [0; 5],
            single(18),
            [0, 0, EXTRACT | HEX],
            [0; 4],
        ),
        // In a string that is there commands stay.
        control(r"\V[1]", [0; 5], single(18), [1, 0, EXTRACT], [0; 4]),
        control(r"\V[1]", [0; 5], single(19), [1, 0, EXTRACT], [0; 4]),
        // Ranges, also backwards and from variables
        control("r", [1, 0, 0, 0, 0], [24, 21], [0, 0, 0], [0; 4]),
        control("s", [3, 0, 0, 0, 0], [2, 1], [0, 0, 0], [0; 4]),
        control("t", [2, 0, 0, 0, 0], [1, 0], [1, 0, 0], [0; 4]),
        control("no", [0; 5], single(-1), [0, 0, 0], [0; 4]),
        control("", [0; 5], single(30), [0, 0, 0], [0; 4]),
        control("no", [0; 5], single(31), [0, 5, 0], [0; 4]),
        control("no", [0; 5], single(31), [6, 0, 0], [0; 4]),
    ];
    let game = compare_with_original(&case("strings", &database, MANIAC, commands));
    let result = strings(&game, [2, 3, 4, 5, 6, 7, 8, 9]);
    let expected = [
        "Text",
        "sab",
        "ab   ",
        "000-26",
        "  ON",
        "OFF",
        "abTextcde",
        "abef",
    ];
    assert_eq!(result[3..5], expected[3..5]);
    assert_eq!(result[6], "abTextcde");
    assert_eq!(
        strings(&game, [10, 11, 12]),
        ["acbc", "cd", "Text, Text,    ab, ab   "]
    );
}

/// Six strings that are never empty, behind all where `split` can write to
const SOURCE: i32 = 1001;

/// Random commands, one in each frame. Those that would end the original are left out: a game
/// that is only here tries them first.
struct Script {
    game: Game,
    commands: Vec<EventCommand>,
    numbers: Numbers,
}

impl Script {
    fn new(database: &Database, encoding: &str, seed: u32, texts: &[&str]) -> Self {
        let case = case("", database, BOTH, Vec::new());
        let mut game = game_with(database.clone(), case.maps[0].clone());
        game.env.encoding = Encoding::for_name(encoding).unwrap();
        game.party.data.party = database.system.party.clone();
        game.env.config.patch_maniac = 1;
        game.env.config.patch_easyrpg = true;
        let mut script = Self {
            game,
            commands: Vec::new(),
            numbers: Numbers(seed),
        };
        script.values(texts);
        script
    }

    /// New values for variables 1 to 10 and the strings from [`SOURCE`] on. Commands read them and
    /// write to others. The variables 9 and 10 have the numbers of these strings.
    fn values(&mut self, texts: &[&str]) {
        for id in 1..=10 {
            let value = match id {
                9 | 10 => self.numbers.between(SOURCE, SOURCE + 5),
                _ => self.numbers.between(-6, 20),
            };
            self.game.variables.op(id, Op::Set, value);
            self.commands.push(set_variable(id, value));
        }
        for id in SOURCE..=SOURCE + 5 {
            let text = self.text(texts);
            self.add(set(id, text));
        }
    }

    fn text<'a>(&mut self, texts: &[&'a str]) -> &'a str {
        texts[self.numbers.below(texts.len() as u32) as usize]
    }

    fn add(&mut self, command: EventCommand) -> bool {
        let goes_on = try_command(&mut self.game, &command);
        if goes_on {
            self.commands.push(command);
        }
        goes_on
    }

    fn compare(self, name: &str, database: &Database, encoding: &str) {
        let game = compare_with_original(&Case {
            encoding,
            ..case(name, database, BOTH, self.commands)
        });
        assert_eq!(game.strings.save_data(), self.game.strings.save_data());
    }
}

const TEXTS: [&str; 20] = [
    "a",
    "abc",
    "abcabc",
    "12",
    "-7",
    "0x1F",
    "ff",
    "7 up",
    "x,y,,z",
    "line1\nline2\r\nline3",
    "\n\nend\n",
    "\u{e9}\u{fc}e\u{e9}",
    " \\v[1]",
    "\\t[1002]\\n[1]",
    "\\V[\\v[2]]\\s[3]\\T[\\v[4]]\\\\",
    "$A \\$",
    "1.5e3",
    "99999999999",
    ",",
    "a b  c",
];

const EXPRESSIONS: [&str; 10] = [
    "a", "[a-c]+", "(a)(b)?", "\\d+", "^.", "$", "[^a]*$", "(.)\\1", "b*", "(,|\\n)",
];

#[test]
fn random_operations() {
    let database = names();
    for seed in 1..=12 {
        let mut script = Script::new(&database, "1252", seed, &TEXTS);
        for round in 0..500 {
            if round % 60 == 59 {
                script.values(&TEXTS);
            }
            let command = random_operation(&mut script, &TEXTS, &EXPRESSIONS);
            script.add(command);
        }
        script.compare(&format!("random-strings-{seed}"), &database, "1252");
    }
}

/// Encodings with texts and regular expressions of their languages. The original takes one byte
/// behind `\` as a command, and the others of a longer character are lost if a command comes next.
/// Such broken characters are left out here.
const LANGUAGES: [(&str, &[&str], &[&str]); 4] = [
    (
        "932",
        &[
            "あいうあ",
            "表示ソソ",
            "ｱｲaあb",
            "表\\v[1]ソ\\n[1]表",
            "\\あ.\\v[1]",
            "\\あ.\\t[1003]",
            "１２3",
            "表、示、ソ",
            "あ　い う",
            "表\n示\r\nソ",
            "12表",
            "、",
            "\\\\あ.\\い.\\v[2]\\う.\\い.",
            "abc",
            "\\v[あ1]\\v[2あ]\\s[\\あ.",
            "￥\\v[1]￥",
        ],
        &[
            "あ",
            "[ぁ-ん]+",
            "(表)(示)?",
            "\\d+",
            "^.",
            "$",
            "\\w",
            "[^あ]*$",
            "(.)\\1",
            "\\b",
            "ソ*",
        ],
    ),
    (
        "949",
        &[
            "가나다가",
            "똠방각하",
            "あ表a가b",
            "가\\v[1]나\\n[1]다",
            "\\가.\\v[1]",
            "\\가.\\t[1003]",
            "１２3",
            "가，나，다",
            "가　나 다",
            "가\n나\r\n다",
            "12가",
            "，",
            "\\\\가.\\나.\\v[2]\\다.\\나.",
            "abc",
            "\\v[가1]\\v[2가]\\s[\\가.",
            "￦\\v[1]￦",
        ],
        &[
            "가",
            "[가-힣]+",
            "(가)(나)?",
            "\\d+",
            "^.",
            "$",
            "\\w",
            "[^가]*$",
            "(.)\\1",
            "\\b",
            "다*",
        ],
    ),
    (
        "1251",
        &[
            "Привет",
            "абваб",
            "Ёё№«»",
            "а\\v[1]б\\n[1]в",
            "\\а.\\v[1]",
            "\\а.\\t[1003]",
            "\u{a0}12\u{a0}",
            "а;б;в",
            "а б в",
            "а\nб\r\nв",
            "12а",
            ";",
            "\\\\а.\\б.\\v[2]\\в.\\б.",
            "abc",
            "\\v[а1]\\v[2а]\\s[\\а.",
        ],
        &[
            "а",
            "[а-я]+",
            "(а)(б)?",
            "\\d+",
            "^.",
            "$",
            "\\w",
            "[^а]*$",
            "(.)\\1",
            "\\b",
            "б*",
        ],
    ),
    (
        "UTF-8",
        &[
            "\u{1f600}a\u{1f601}",
            "가あаé",
            "\\\u{1f600}.\\v[1]",
            "e\u{301}\u{200b}\u{feff}x",
            "가\\v[1]あ\\n[1]",
            "a\u{85}b\u{2028}c",
            "12\u{1f600}",
            "\n가\rあ\r\n",
            "\u{1f600}",
        ],
        &[
            "\u{1f600}",
            "[가-\u{1f600}]+",
            "(.)\\1",
            ".",
            "$",
            "\\s",
            "\\b",
            "\\W",
        ],
    ),
];

#[test]
fn random_operations_in_other_languages() {
    for (encoding, texts, expressions) in LANGUAGES {
        let mut database = names();
        for (actor, name) in database.actors.iter_mut().zip(texts) {
            actor.name = (*name).into();
        }
        // The others make broken characters, or the original ends.
        for seed in [1, 3, 5] {
            let mut script = Script::new(&database, encoding, seed, texts);
            for round in 0..500 {
                if round % 60 == 59 {
                    script.values(texts);
                }
                let command = random_operation(&mut script, texts, expressions);
                script.add(command);
            }
            let name = format!("random-strings-{encoding}-{seed}");
            script.compare(&name, &database, encoding);
        }
    }
}

fn random_operation(script: &mut Script, texts: &[&str], expressions: &[&str]) -> EventCommand {
    let operation = script
        .numbers
        .one_of(&[0, 0, 0, 0, 1, 1, 2, 3, 4, 5, 8, 9, 10, 6]);
    let function = script
        .numbers
        .one_of(&[0, 1, 2, 3, 4, 6, 7, 8, 9, 10, 13, 14, 14, 5]);
    let makes_text = operation < 2;
    let is_regex = matches!(operation, 9 | 10);
    let mut text = script.text(texts).to_owned();
    if is_regex {
        text = script.text(expressions).to_owned();
    }
    let n = &mut script.numbers;

    // The numbers of the strings
    let mut modes = [n.one_of(&[0, 0, 1, 1, 2, 3, 5]), 0, 0, 0, 0];
    let mut target = [n.between(-1, 12), n.between(-1, 12)];
    if let 2 | 3 = modes[0] {
        target = [n.between(1, 8), n.between(1, 8)];
    }
    let mut args = [0; 4];
    // A constant text, a string or a string with the number in a variable. The original reads out
    // of the text for some places in an empty one.
    let has_place = makes_text && matches!(function, 7 | 9 | 13);
    let mut text_argument = |n: &mut Numbers, index: usize, modes: &mut [i32; 5]| {
        let mode = n.one_of(&[0, 0, 1, 2]);
        modes[index + 1] = mode;
        args[index] = match mode {
            1 => n.between(SOURCE, SOURCE + 5),
            _ => n.between(if has_place { 9 } else { 1 }, 10),
        };
    };
    let number = |n: &mut Numbers| match n.below(3) {
        0 => (1, n.between(1, 10)),
        _ => (0, n.between(-6, 8)),
    };
    let mut numbers = Vec::new();
    match (operation, function) {
        (0 | 1, 6 | 8 | 14) => {
            for index in 0..3 {
                text_argument(n, index, &mut modes);
            }
        }
        (0 | 1, 7) => {
            text_argument(n, 0, &mut modes);
            text_argument(n, 2, &mut modes);
            numbers = vec![1];
        }
        (0 | 1, 1 | 2) => numbers = vec![0, 1],
        (0 | 1, 3 | 4) => numbers = vec![1],
        (2 | 3 | 8, _) => {}
        _ => {
            text_argument(n, 0, &mut modes);
            numbers = vec![1, 2];
        }
    }
    for index in numbers {
        (modes[index + 1], args[index]) = number(n);
    }
    // Constant texts are parts of the one of the command.
    if makes_text && matches!(function, 6 | 7 | 8 | 14) {
        text.clear();
        for index in [0, 1, 2] {
            if modes[index + 1] == 0 && (function != 7 || index != 1) {
                let part = match (function, index) {
                    (14, 1) => script.text(expressions),
                    (14, 2) => script.text(&["-", "[$&]", "$1$1", "$`.$'", "$$2"]),
                    _ => script.text(texts),
                };
                args[index] = part.chars().count() as i32;
                text += part;
            }
        }
    }
    let n = &mut script.numbers;
    match operation {
        0 | 1 if let 3 | 4 = function => {
            let any = n.between(0, 19);
            args[0] = n.one_of(&[0, 0, 1, 2, any, 18, 18]);
            // The original crashes for a common event below 1.
            args[1] = n.between(i32::from(args[0] == 13), 5);
            args[2] = n.between(0, 1);
            modes[2] = 0;
        }
        // Where numbers go to
        2 | 3 => args[0] = n.between(0, 20) + 11,
        4 => (modes[2], args[1]) = (0, n.between(11, 20)),
        9 | 10 => {
            (modes[2], args[1], args[3]) = (0, n.between(11, 20), n.between(-1, 12));
            // Only these are never empty.
            modes[0] = n.between(0, 1);
            target = [n.between(SOURCE, SOURCE + 5), n.between(SOURCE, SOURCE + 5)];
        }
        5 => {
            (modes[2], args[1]) = (0, n.between(-3, 12));
            (modes[3], args[2]) = (0, n.between(11, 20));
        }
        8 => args[0] = n.between(-1, 12),
        _ => {}
    }
    let flags = n.one_of(&[0, 0, EXTRACT, EXTRACT | HEX, HEX, ONLY_FIRST]);
    control(&text, modes, target, [operation, function, flags], args)
}

const JSON: [&str; 14] = [
    r#"{"name":"Aina","level":5,"atk":[1,5,10],"skills":[{"name":"Sword"},{"atk":20}],"b":true}"#,
    r#"{"a":{"b":{"c":[[1],[2,3],[]]}},"level":null}"#,
    r#"[1, "2", {"name": "Aina"}, [], {}, 1.0, -2.5e30, false]"#,
    r#"{"2":"two","1":"one","1":"again","":0,"a/b":1,"a~b":2}"#,
    r#"[[[[[[5]]]]]]"#,
    r#"{"text":"\"quoted\"\n\u00e9\ud83d\ude00\\"}"#,
    "[]",
    "{}",
    "17",
    r#""text""#,
    " null ",
    "[1,2",
    "{name:1}",
    "[0.1,1e15,1e16,123456789012345678901234567890,18446744073709551615,-0.0,1E-7]",
];

const PATHS: [&str; 26] = [
    "/",
    "/name",
    "/level",
    "/atk",
    "/atk/0",
    "/atk/2",
    "/atk/3",
    "/atk/-",
    "/skills",
    "/skills/0",
    "/skills/1/atk",
    "/b",
    "/a/b/c",
    "/a/b/c/1",
    "/a/b/c/1/0",
    "/a",
    "/missing",
    "/missing/new",
    "/0",
    "/2/name",
    "/3",
    "/12",
    "/a~1b",
    "/a~0b",
    "/text",
    "no",
];

#[test]
fn random_json_commands() {
    let database = names();
    for seed in 1..=8 {
        let mut script = Script::new(&database, "1252", seed, &JSON);
        for round in 0..500 {
            if round % 40 == 39 {
                script.values(&JSON);
            }
            let (command, source) = random_json_command(&mut script);
            if !script.add(command)
                && let Some(id) = source
            {
                // It can have changed the values that are kept for the source.
                let text = script.text(&JSON);
                script.add(set(id, text));
            }
        }
        script.compare(&format!("random-json-{seed}"), &database, "1252");
    }
}

/// The command and the string that it reads
fn random_json_command(script: &mut Script) -> (EventCommand, Option<i32>) {
    let mut path = script.text(&PATHS).to_owned();
    let json = script.text(&JSON);
    let n = &mut script.numbers;
    let mut p = [0; 11];
    p[1] = n.one_of(&[0, 0, 0, 1, 1, 1, 2, 3, 3, 4, 5, 5, 6, 6, 7, 7, 8, 9]);
    let source = n.between(SOURCE - 3, SOURCE + 5);
    let is_constant = n.below(6) == 0;
    if is_constant {
        p[3] = json.chars().count() as i32;
    } else {
        (p[2], p[3]) = (1, source);
    }
    p[5] = n.one_of(&[0, 1, 1, 2, 2, 2, 2, 3]);
    p[7] = match p[5] {
        2 if n.below(3) == 0 => source,
        2 => n.between(SOURCE - 3, SOURCE + 5),
        _ => n.between(1, 20),
    };
    p[10] = n.one_of(&[0, 0, 0, 1, 2, 4, 8, 12]);
    if n.below(8) == 0 {
        // A path with an index from a variable
        path = format!("/atk/\\v[{}]", n.between(1, 10));
        p[10] |= 1;
    }
    p[9] = path.chars().count() as i32;
    if is_constant {
        path += json;
    }
    let command = text_command(EventCommand::EASYRPG_PROCESS_JSON, 0, &path, &p);
    (command, (!is_constant).then_some(source))
}

/// Modes of the parameters, and nothing happens without the patches.
#[test]
fn json_commands_without_a_patch() {
    let database = names();
    let json = |text, parameters: [i32; 11]| {
        text_command(EventCommand::EASYRPG_PROCESS_JSON, 0, text, &parameters)
    };
    let text = r#"/a{"a":[4,5,"six"]}"#;
    for options in [&[][..], MANIAC, &["--patch-easyrpg"], BOTH] {
        let commands = vec![
            set_variable(1, 2),
            set_variable(2, 1),
            set_variable(3, 12),
            // The length to a variable, with all numbers from variables but the text
            json(text, [1, 1, 0, 17, 1, 2, 1, 3, 0, 2, 0]),
            // To a switch and to a string
            json(text, [0, 8, 0, 17, 0, 0, 0, 4, 0, 2, 0]),
            json(text, [0, 0, 0, 17, 0, 2, 0, 4, 0, 2, 4]),
            json("/2", [0, 0, 1, 4, 0, 2, 0, 5, 0, 2, 0]),
            json("/2", [0, 0, 2, 4, 0, 2, 0, 5, 0, 2, 0]),
            set(6, "/0"),
            json("", [0, 7, 1, 4, 0, 1, 0, 13, 1, 6, 0]),
            json("", [0, 7, 1, 4, 0, 1, 0, 14, 2, 1, 0]),
        ];
        let name = format!("json-{}", options.len());
        let game = compare_with_original(&case(&name, &database, options, commands));
        let with_json = options.contains(&"--patch-easyrpg");
        assert_eq!(game.variables.get(12), if with_json { 3 } else { 0 });
        assert_eq!(game.strings.get(4).is_empty(), options != BOTH);
    }
}

/// Commands with all kinds of numbers in messages and choices
#[test]
fn random_messages() {
    const PARTS: [&str; 44] = [
        "\\T[1]",
        "\\t[2]",
        "\\T[\\V[1]]",
        "\\T[99]",
        "\\T[\\T[3]]",
        "\\T[4]",
        "\\T[6]",
        "\\T[7]",
        "\\T",
        "\\T[",
        "\\V[1]",
        "\\v[\\v[3]]",
        "\\V[1,2]",
        "\\N[1]",
        "\\n[0]",
        "\\n[\\t[3]]",
        "\\C[1]",
        "\\C[3,1]",
        "\\c[\\V[3],1]",
        "\\C[25]",
        "\\C[4",
        "$A",
        "$[3]",
        "$[2,1]",
        "$[\\V[2]]",
        "$[1,\\v[3]]",
        "$[60,9]",
        "$[\\T[3]]",
        "$[",
        "$[1",
        "$",
        "\\$",
        "\\_",
        "\\\\",
        "\\S[3]",
        "\\s[\\T[3]]",
        "\\.",
        "\\>",
        "\\<",
        "\\!",
        "word",
        " ",
        "\u{e9}",
        "\\Q",
    ];
    let mut database = menu_database(2003);
    database.actors[0].name = "A\\V[1]$[5]".into();
    for seed in 1..=6 {
        let mut numbers = Numbers(seed);
        let mut text = |count| -> String {
            let part = |_| PARTS[numbers.below(PARTS.len() as u32) as usize];
            (0..count).map(part).collect()
        };
        let mut commands = values_for_messages();
        for number in 0..12 {
            commands.push(message(&text(6)));
            commands.extend((0..number % 4).map(|_| line(&text(5))));
            if number % 3 == 0 {
                commands.push(message(&text(2)));
                commands.push(command(EventCommand::SHOW_CHOICE, &[0]));
                for index in 0..3 {
                    let code = EventCommand::SHOW_CHOICE_OPTION;
                    commands.push(text_command(code, 0, &text(3), &[index]));
                }
                commands.push(command(EventCommand::SHOW_CHOICE_END, &[]));
            }
        }
        // Without the patch these are other texts.
        let options = if seed == 6 { &[] } else { MANIAC };
        let game = compare_with_original(&Case {
            frames: 1500,
            keys: |frame| match frame % 9 {
                0 => vec![Button::Decision],
                _ => vec![],
            },
            options,
            ..menu_case("random-messages", &database, commands)
        });
        assert!(!game.map.events[0].data.base.active, "too few frames");
    }
}

/// Texts of messages, names, choices and the files of faces in other languages
#[test]
fn random_messages_in_other_languages() {
    const PARTS: [&str; 30] = [
        "\\T[1]",
        "\\T[2]",
        "\\T[3]",
        "\\T[4]",
        "\\T[5]",
        "\\T[6]",
        "\\T[7]",
        "\\T[\\V[1]]",
        "\\N[1]",
        "\\n[\\V[1]]",
        "\\V[1]",
        "\\V[1,6]",
        "\\C[\\V[4]]",
        "\\C[\\V[2]]",
        "\\C[-1]",
        "\\S[20]",
        "\\S[1]",
        "\\S[\\V[2]]",
        "$[\\V[1]]",
        "$[1,2]",
        "$A",
        "$z",
        "\\_",
        "\\.",
        "\\>",
        "\\<",
        "\\!",
        "\\\\",
        "\\",
        " ",
    ];
    for (encoding, texts, _) in LANGUAGES {
        let mut database = menu_database(2003);
        let face = ["顔", "얼굴", "Лица", "\u{1f600}"][match encoding {
            "932" => 0,
            "949" => 1,
            "1251" => 2,
            _ => 3,
        }];
        for (actor, name) in database.actors.iter_mut().zip(texts) {
            actor.name = (*name).into();
        }
        for seed in 1..=2 {
            let mut numbers = Numbers(seed * 77);
            let mut commands = values_for_messages();
            commands.push(set(8, face));
            for (id, text) in (1..).zip(texts.iter().take(4)) {
                commands.push(set(id, text));
            }
            let mut text = |count| -> String {
                let part = |_| match numbers.below(3) {
                    0 => PARTS[numbers.below(PARTS.len() as u32) as usize],
                    _ => texts[numbers.below(texts.len() as u32) as usize],
                };
                let text: String = (0..count).map(part).collect();
                let mut result = String::new();
                let mut last = ' ';
                for character in text.chars().filter(|c| !matches!(c, '\r' | '\n')) {
                    result.push(character);
                    if last == '\\' && !character.is_ascii() {
                        result.push('.');
                    }
                    last = character;
                }
                result
            };
            for number in 0..14 {
                let position = [number % 2, number % 3, 0, 0];
                commands.push(command(EventCommand::MESSAGE_OPTIONS, &position));
                // The name of the file itself, or in string 8
                let code = EventCommand::CHANGE_FACE_GRAPHIC;
                let (name, mode) = [("", 0), (face, 0), ("", 1)][number as usize % 3];
                let parameters = [number % 16, number % 2, number / 2 % 2, mode, 8];
                commands.push(text_command(code, 0, name, &parameters));
                commands.push(message(&text(5)));
                commands.extend((0..number % 4).map(|_| line(&text(4))));
                if number % 4 == 1 {
                    commands.push(command(EventCommand::INPUT_NUMBER, &[3, 5]));
                }
                if number % 3 == 0 {
                    commands.push(message(&text(2)));
                    commands.push(command(EventCommand::SHOW_CHOICE, &[0]));
                    for index in 0..3 {
                        let code = EventCommand::SHOW_CHOICE_OPTION;
                        commands.push(text_command(code, 0, &text(3), &[index]));
                    }
                    commands.push(command(EventCommand::SHOW_CHOICE_END, &[]));
                }
            }
            let mut files = images();
            let faces = files.iter().find(|(name, _)| *name == "FaceSet/faces.png");
            let content = faces.unwrap().1.clone();
            let path = format!("FaceSet/{face}.png");
            files.push((&path, content));
            let game = compare_with_original(&Case {
                frames: 2800,
                keys: |frame| match frame % 9 {
                    0 => vec![Button::Decision],
                    _ => vec![],
                },
                options: MANIAC,
                encoding,
                files,
                ..menu_case(&format!("messages-{encoding}-{seed}"), &database, commands)
            });
            assert!(!game.map.events[0].data.base.active, "too few frames");
        }
    }
}

/// Texts of the database are drawn as they are, but symbols can have variables.
#[test]
fn symbols_in_menus() {
    let mut database = menu_database(2003);
    database.terms.gold = "$[1]G".into();
    database.terms.lvl_short = "$[\\V[1]]".into();
    database.terms.command_item = "$[3,\\V[3]]\\V[1]Items".into();
    database.terms.command_skill = "$[\\T[3]] \\T[1]".into();
    database.actors[0].title = "$[\\V[2],".into();
    database.items[0].name = "$[60,1]$[7]Sword".into();
    database.items[0].description = "$[\\V[4]]$A $[1,1,1]".into();
    for options in [&[][..], MANIAC] {
        let mut commands = values_for_messages();
        commands.push(command(EventCommand::CHANGE_ITEMS, &[0, 0, 1, 0, 2]));
        commands.push(command(EventCommand::OPEN_MAIN_MENU, &[]));
        compare_with_original(&Case {
            frames: 200,
            keys: |frame| presses(frame - 60, &[Button::Decision, Button::Down]),
            options,
            files: images(),
            ..menu_case("symbols-in-menus", &database, commands)
        });
    }
}

/// Two texts that get a place of their own size
#[test]
fn symbols_in_other_texts() {
    let mut database = menu_database(2003);
    database.terms.exit_game_message = "$[\\V[1]]Really quit?$[\\T[3]]".into();
    let mut commands = values_for_messages();
    commands.push(command(EventCommand::OPEN_MAIN_MENU, &[]));
    compare_with_original(&Case {
        frames: 150,
        keys: |frame| presses(frame - 30, &[Button::Up, Button::Decision]),
        options: MANIAC,
        ..menu_case("symbols-in-the-end", &database, commands)
    });

    let mut database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    database.terms.miss = "$[\\V[1]]Miss$[\\V[2]]".into();
    database.terms.maniac_exp_received_a = "You".into();
    database.terms.maniac_item_received_a = "The".into();
    for enemy in &mut database.enemies {
        enemy.miss = true;
    }
    for troop_id in [1, 2] {
        let start = Start {
            troop_id,
            commands: values_for_messages(),
            keys: fight,
            options: &["--patch-maniac", "1", "--engine", "rpg2k3e"],
            ..Default::default()
        };
        battle("symbols-in-a-battle", &database, start);
    }
}

/// The messages for a level and a skill, with the words that the patch puts before them
#[test]
fn terms_of_the_patch() {
    let mut database = menu_database(2003);
    database.terms.level_up = " is the level".into();
    database.terms.skill_learned = " learned".into();
    database.terms.maniac_level_up_a = "Now".into();
    database.terms.maniac_level_up_b = "has".into();
    database.terms.maniac_level_up_c = "as".into();
    database.terms.maniac_skill_learned_a = "And".into();
    for engine in ["rpg2k", "rpg2k3", "rpg2k3e"] {
        for patch in [&[][..], MANIAC] {
            let level = command(EventCommand::CHANGE_LEVEL, &[0, 0, 0, 0, 8, 1]);
            compare_with_original(&Case {
                frames: 300,
                keys: taps,
                options: &[&["--engine", engine], patch].concat(),
                ..menu_case("terms-of-the-patch", &database, vec![level])
            });
        }
    }
}

/// `file` and `toFile`: what is written can be read again, also with another spelling.
#[test]
fn text_files() {
    let write = |id, name: &str, encoding, flags| {
        control(name, [0; 5], [id, id], [7, 0, flags], [0, encoding, 0, 0])
    };
    let read =
        |id, name: &str, encoding| control(name, [0; 5], [id, id], [0, 12, 0], [0, encoding, 0, 0]);
    let database = names();
    let commands = vec![
        set_variable(1, 7),
        set(1, "\u{e9}one\r\ntwo\n"),
        set(2, "7"),
        read(3, "there", 0),
        read(5, "THERE.TXT", 0),
        read(6, "missing", 0),
        read(7, "table.csv", 0),
        read(8, "in/folder", 0),
        read(9, "marked", 1),
        read(10, "marked", 0),
        // Overwrites the files, also with another spelling
        write(2, "there", 0, 0),
        read(11, "there", 0),
        write(1, "There", 0, 0),
        read(12, "there", 0),
        read(13, "table", 1),
        write(1, "new", 1, 0),
        read(14, "new", 1),
        read(15, "NEW", 0),
        // The original finds a file in a new folder only sometimes before the next start.
        write(1, "new\\folder/a", 0, 0),
        read(16, "new/folder/a", 0),
        write(2, "number\\V[1]\\T[2]", 0, EXTRACT),
        read(17, "number77", 0),
        write(2, "name.csv", 0, 0),
        read(19, "name.csv", 0),
        write(2, "star.dat*", 0, 0),
        read(20, "star.dat", 0),
        read(21, "star.dat*.txt", 0),
        // Not in the folder of texts, but still in that of the game
        write(2, "../beside", 0, 0),
        read(22, "../beside", 0),
        read(23, "../../beside", 0),
        // A string that does not exist
        write(40, "empty", 0, 0),
        read(1, "empty", 0),
    ];
    for options in [MANIAC, BOTH] {
        let game = compare_with_original(&Case {
            files: vec![
                ("Text/there.txt", b"caf\xe9\n".to_vec()),
                ("Text/table.csv", b"1,2".to_vec()),
                ("Text/In/folder.TXT", b"in a folder".to_vec()),
                ("Text/marked.txt", b"\xef\xbb\xbfutf-8".to_vec()),
            ],
            ..case("text-files", &database, options, commands.clone())
        });
        let texts = strings(&game, [3, 5, 6, 7, 8, 9, 11, 12]);
        let (there, new) = ("caf\u{e9}\n", "\u{e9}one\r\ntwo\n");
        let expected = [there, there, "", "1,2", "in a folder", "utf-8", "7", new];
        assert_eq!(texts, expected);
        assert_eq!(strings(&game, [14, 16, 17, 22]), [new, new, "7", "7"]);
        assert_eq!(
            strings(&game, [20, 1]),
            [if options == BOTH { "7" } else { "" }, ""]
        );
    }
}

/// Names and contents of files in other languages
#[test]
fn text_files_in_other_languages() {
    let write = |id, name: &str, encoding, flags| {
        control(name, [0; 5], [id, id], [7, 0, flags], [0, encoding, 0, 0])
    };
    let read =
        |id, name: &str, encoding| control(name, [0; 5], [id, id], [0, 12, 0], [0, encoding, 0, 0]);
    let database = names();
    // For the last ones no character of the encoding fits
    let contents: [(&str, [&str; 3], &[u8]); 3] = [
        (
            "932",
            ["表示ソ", "한글é", "ダタ"],
            b"\x95\x5c\x8e\xa6\x83\x5c\r\n\x82\xa0\x5c\xb1\x80\xfd\x81",
        ),
        (
            "949",
            ["똠방각하", "éあ", "가나"],
            b"\x8c\x63\xb9\xe6\r\n\xb0\xa1\x5c\x80\xff\xfe\xb0",
        ),
        (
            "1251",
            ["Привет", "가é", "Й"],
            b"\xcf\xf0\xe8\r\n\x98\xa8\xb8\xa0\xb9\x5c",
        ),
    ];
    for (encoding, [text, other, name], bytes) in contents {
        let commands = vec![
            set(1, &format!("{text}\r\n{text}\n")),
            set(2, other),
            set(20, name),
            read(3, name, 0),
            read(5, &name.to_uppercase(), 0),
            read(6, &name.to_lowercase(), 0),
            read(7, "utf", 0),
            read(8, "utf", 1),
            write(1, &format!("new{name}"), 0, 0),
            read(9, &format!("NEW{name}"), 0),
            write(1, &format!("{name}/{name}"), 0, 0),
            read(10, &format!("{name}/{name}"), 0),
            write(2, "other", 0, 0),
            read(11, "other", 0),
            write(2, "other8", 1, 0),
            read(12, "other8", 1),
            write(2, "\\t[20]\\t[20]", 1, EXTRACT),
            read(13, &format!("{name}{name}"), 1),
            write(2, "", 0, 0),
            read(14, "", 0),
            write(2, "*", 0, 0),
            read(15, "*", 0),
            write(2, "/", 0, 0),
            read(16, "/", 0),
            write(2, "a:b", 0, 0),
            read(17, "a:b", 0),
            write(2, "trailing. ", 0, 0),
            read(18, "trailing. ", 0),
            write(2, "./dot/./x", 0, 0),
            read(19, "dot//x", 0),
        ];
        // The original does not find files in a folder that a command has made.
        let in_folder = format!("Text/{name}/a.txt");
        let path = format!("Text/{name}.TxT");
        let game = compare_with_original(&Case {
            encoding,
            files: vec![
                (&path, bytes.to_vec()),
                (&in_folder, b"a".to_vec()),
                ("Text/dot/a.txt", b"a".to_vec()),
                (
                    "Text/utf.txt",
                    "\u{feff}表가Йé\u{1f600}\r\n".as_bytes().to_vec(),
                ),
            ],
            ..case(
                &format!("text-files-{encoding}"),
                &database,
                MANIAC,
                commands,
            )
        });
        assert_eq!(game.strings.get(9), format!("{text}\r\n{text}\n"));
    }
}

/// The mouse and the key for skipping, as the options of messages allow them, also after saving
/// and loading
#[test]
fn options_for_messages() {
    let option = |kind, value, flags| {
        command(
            EventCommand::MANIAC_SET_GAME_OPTION,
            &[0, kind, value, flags],
        )
    };
    let database = menu_database(2003);
    let mut commands = values_for_messages();
    for (kind, value, flags) in [
        (1, 0, 0),
        (4, 0, 0),
        (1, 0, 16),
        (4, 1, 0),
        (1, 0, 0),
        (4, 0, 16),
        (1, 0, 17),
    ] {
        commands.push(option(kind, value, flags));
        for _ in 0..3 {
            commands.push(message("A text with some letters \\T[1]"));
            commands.push(line("and another line\\!, more"));
        }
        commands.push(message("Number"));
        commands.push(command(EventCommand::INPUT_NUMBER, &[2, 5]));
        commands.push(message("Choice"));
        commands.push(command(EventCommand::SHOW_CHOICE, &[0]));
        commands.push(text_command(EventCommand::SHOW_CHOICE_OPTION, 0, "a", &[0]));
        commands.push(text_command(EventCommand::SHOW_CHOICE_OPTION, 0, "b", &[1]));
        commands.push(command(EventCommand::SHOW_CHOICE_END, &[]));
    }
    for options in [MANIAC, BOTH, &["--patch-maniac", "1", "--test-play"]] {
        let game = compare_with_original(&Case {
            frames: 6000,
            // The mouse for a while, then the key for skipping, then both, then Return for what is
            // left
            keys: |frame| match (frame / 150 % 4, frame % 20, frame % 12) {
                (0, ..2, _) => vec![Button::MouseLeft],
                (1, ..) => vec![Button::Shift],
                (2, ..2, _) => vec![Button::MouseLeft, Button::Shift],
                (3, _, ..2) => vec![Button::Decision],
                _ => vec![],
            },
            options,
            ..menu_case("options-for-messages", &database, commands.clone())
        });
        assert!(!game.map.events[0].data.base.active, "too few frames");
    }
}
