//! Plugins of the DynRPG patch that events call and that rewrite commands, and the clock.

use super::drawing_map::screen_of_size;
use super::interpreter::Numbers;
use super::messages::{line, message};
use super::scene_menu::{images, menu_database};
use super::*;
use crate::engine::dynrpg::{self, Plugin};
use crate::engine::game::{Game, InterpreterId};
use crate::engine::output::{Level, take_messages};
use crate::engine::scene::SceneKind;
use crate::lcf::EventPageCondition;
use EventCommand as C;
use EventPage as P;

const DYNRPG: &[&str] = &["--patch-dynrpg"];

/// A comment, more lines of it are other commands.
fn comment(text: &str) -> Vec<EventCommand> {
    let mut lines = text.split('\n');
    let first = text_command(C::COMMENT, 0, lines.next().unwrap(), &[]);
    let others = lines.map(|line| text_command(C::COMMENT_2, 0, line, &[]));
    [first].into_iter().chain(others).collect()
}

fn comments(texts: &[&str]) -> Vec<EventCommand> {
    texts.iter().flat_map(|text| comment(text)).collect()
}

/// They run one time.
fn once(id: i32, mut commands: Vec<EventCommand>) -> Event {
    commands.push(command(C::ERASE_EVENT, &[]));
    event(id, id, 0, P::TRIGGER_PARALLEL, commands)
}

fn game_with_patch(commands: Vec<EventCommand>) -> Game {
    let mut game = game(vec![once(1, commands)]);
    game.env.config.patch_dynrpg = true;
    game.variables.set_warnings(0);
    take_messages();
    game
}

fn warnings() -> Vec<String> {
    let messages = take_messages().into_iter();
    let warnings = messages.filter(|message| message.level == Level::Warning);
    warnings.map(|message| message.text).collect()
}

/// "easyrpg dynrpg invoke" of `tests/dynrpg.cpp`
#[test]
fn functions_of_the_player() {
    let mut game = game_with_patch(vec![]);
    let mut invoke = |comment| {
        assert!(dynrpg::invoke(
            &mut game,
            InterpreterId::Foreground,
            comment
        ));
        (game.variables.get(1), warnings())
    };
    let fine = |value| (value, vec![]);
    let wrong = |value, warning: &str| (value, vec![warning.to_owned()]);
    assert_eq!(invoke("@easyrpg_add 1, 2, 4"), fine(6));
    assert_eq!(
        invoke("@easyrpg_add 1, 2, a"),
        wrong(6, "easyrpg_add: Arg 0 (a) is not an integer")
    );
    assert_eq!(
        invoke("@easyrpg_add 1"),
        wrong(6, "easyrpg_add: Got 1 args (needs 2 or more)")
    );
    assert_eq!(invoke("@easyrpg_add 1, 2"), fine(2));
    assert_eq!(invoke("@call easyrpg_add, 1, 4.3, 7.7"), fine(11));
    assert_eq!(invoke("@call call, easyrpg_add, 1, 4, 8, -14.0"), fine(-2));
    assert_eq!(
        invoke("@call easyrpg_xxx, 1, 4, 7"),
        wrong(-2, "Unsupported DynRPG function: call")
    );
    assert_eq!(
        invoke("@unknownfunc 1, 2, 3"),
        wrong(-2, "Unsupported DynRPG function: unknownfunc")
    );
    // Each `call` in the original is one of the program, so this ends it
    let nested = "@call ".to_owned() + &"call,".repeat(100_000);
    assert_eq!(
        invoke(&nested),
        wrong(-2, "call: Empty RPGSS function name")
    );
}

/// "Overwrite is undone after execution" and the others of `tests/dynrpg_params.cpp`
#[test]
fn changed_commands_come_back() {
    let commands = [
        comments(&["@dynparams_add_param 6, 42", "@dynparams_overwrite_next"]),
        // The second time without a change
        vec![text_command(C::LABEL, 0, "", &[1])],
        vec![count(3), set_variable(1, 5), set_variable(2, 1)],
        // Now it is as it was
        vec![wait(1), command(C::JUMP_TO_LABEL, &[1])],
    ];
    let mut game = game_with_patch(commands.concat());
    update_map(&mut game);
    // The label took the change, but it has no parameter 6
    assert_eq!(
        warnings(),
        ["DynParams: Command 12110 has no parameter 6 (it has 1)"]
    );
    assert_eq!(game.variables.get(1), 5);

    let commands = [
        comments(&["@dynparams_add_param 6, 42", "@dynparams_overwrite_next"]),
        vec![set_variable(1, 5), wait(1), count(2)],
    ];
    let mut game = game_with_patch(commands.concat());
    update_map(&mut game);
    assert_eq!(game.variables.get(1), 42);
    let interpreter = game.event(0).interpreter.as_ref().unwrap();
    assert_eq!(interpreter.stack[0].commands[2].parameters[5], 5);
    // The page itself was never changed
    assert_eq!(game.event(0).commands()[2].parameters[5], 5);
}

#[test]
fn comments_are_read_as_a_whole() {
    let mut game = game_with_patch(comments(&[
        // Builds a comment for another plugin
        "@dynparams_append_string @easyrpg_add 1, 2, ",
        "@dynparams_append_number 4",
        "@dynparams_overwrite_next",
        "@easyrpg_add 1, 0, 0",
        "next",
        // The other line is no command
        "Use the command\n@easyrpg_add 2, 2, 4",
        "@easyrpg_add 3, 2,\n\n4",
    ]));
    update_map(&mut game);
    assert_eq!([1, 2, 3].map(|id| game.variables.get(id)), [6, 0, 6]);
    assert!(warnings().is_empty());
}

/// Two events: what one of them wants changed the other one gets.
#[test]
fn changes_are_for_the_next_command_of_any_event() {
    let texts = [
        "@dynparams_message_line_append_number 1, 7",
        "@dynparams_message_line_append_string 1, \" slimes!\"",
        "@dynparams_add_param 6, 9",
        "@dynparams_overwrite_next",
    ];
    let a = event(1, 0, 0, P::TRIGGER_PARALLEL, comments(&texts));
    let commands = vec![
        text_command(C::CONTROL_VARS, 0, "old", &[0, 1, 1, 0, 0, 5, 0]),
        wait(1),
    ];
    let b = event(2, 1, 0, P::TRIGGER_PARALLEL, commands);
    let mut game = game(vec![a, b]);
    game.env.config.patch_dynrpg = true;
    update_map(&mut game);
    assert_eq!(game.variables.get(1), 9);
    let interpreter = game.event(1).interpreter.as_ref().unwrap();
    assert_eq!(interpreter.stack[0].commands[0].string, "old");
}

/// Wrong and right arguments. The warnings are on the screen.
#[test]
fn calls_with_all_kinds_of_arguments() {
    let mut database = menu_database(2003);
    database.actors[0].name = "Alex".into();
    let texts = [
        "@easyrpg_add 1, 2, 4",
        "@EasyRPG_Add 2, 0x10, -3.9, +5",
        "@easyrpg_add 1, 2, a, b",
        "@easyrpg_add 1",
        "@easyrpg_add",
        "@easyrpg_add 3, 99999999999",
        "@easyrpg_add 3, 2147483647, 1",
        "@easyrpg_add V1, VV1, \"3\"",
        "@easyrpg_add 0, 4",
        "@easyrpg_add 7,,",
        "@easyrpg_add,5",
        "@easyrpg_add \"8\n\" \n, 1\n2, 3\n\n",
        "@easyrpg_output info, \"Hello $1 $2 $$ $x $\", a b, V1",
        "@easyrpg_output WARNING, \"$2\", a",
        "@easyrpg_output warning, \"$1 $1\", N1, N9, NV1, N",
        "@easyrpg_output debug, x",
        "@easyrpg_output what, x",
        "@easyrpg_output info",
        "@call easyrpg_add, 4, 5",
        "@call call, Call, easyrpg_add, 5, 5, 6",
        "@call",
        "@call \"\"",
        "@call \"EasyRPG_add\", 1, 2",
        "@call nothing, 1",
        "@ no_name",
        "@unknown",
        "@Text \"b\"c",
        " @easyrpg_add 6, 6",
    ];
    // Two of them at a time can be read
    let texts = texts
        .chunks(2)
        .flat_map(|texts| [comments(texts), vec![wait(3)]].concat());
    for options in [DYNRPG, &["--patch-dynrpg", "--patch-maniac"]] {
        let commands = texts.clone().collect();
        compare_with_original(&Case {
            frames: 400,
            pixels: Some(2),
            options,
            files: images(),
            ..Case::new(
                "dynrpg-calls",
                &database,
                vec![map_with(vec![once(1, commands)])],
            )
        });
    }
}

/// Comments of random parts. Variables, warnings and the commands that they change are the same.
#[test]
fn random_comments() {
    let mut database = menu_database(2003);
    database.commonevents = vec![common_event(
        1,
        CommonEvent::TRIGGER_CALL,
        0,
        vec![count(15), wait(0)],
    )];
    const FUNCTIONS: &[&str] = &[
        "@easyrpg_add ",
        "@easyrpg_add 5, V5, ",
        "@easyrpg_add 1, 1, ",
        "@easyrpg_output warning, ",
        "@easyrpg_output info, \"$1 $2 $$1\", ",
        "@call easyrpg_add, ",
        "@call ",
        "@dynparams_add_param ",
        "@dynparams_add_param 6, ",
        "@dynparams_set_index ",
        "@dynparams_append_string ",
        "@dynparams_append_number ",
        "@dynparams_message_line_append_string 1, ",
        "@dynparams_message_line_append_number ",
        "@dynparams_overwrite_next",
        "@dynparams_overwrite_next",
        "@dynparams_list_params",
        "@",
    ];
    const PARTS: &[&str] = &[
        "1",
        "2",
        "7",
        "3",
        "-4",
        "+5",
        ".",
        "0x",
        "e",
        "E2",
        "9999999999",
        "V",
        "v2",
        "VV3",
        "N",
        "nV",
        "N1",
        "T1",
        "tv",
        "$",
        "$1",
        "$2",
        "$$",
        "\"",
        "\"\"",
        "\"a b\"",
        "x",
        " ",
        ", ",
        ", ",
        ",",
        ",",
        "\n",
        "A",
        "\u{e9}",
    ];
    for seed in 1..=20 {
        let mut numbers = Numbers(seed);
        let mut one_of = |parts: &[&'static str]| parts[numbers.below(parts.len() as u32) as usize];
        let mut commands = Vec::new();
        for number in 0..90 {
            let mut text = String::from(one_of(FUNCTIONS));
            if text.len() == 1 || text.ends_with(' ') {
                for _ in 0..number % 7 {
                    text += one_of(PARTS);
                }
            }
            commands.extend(comment(&text));
            match number % 9 {
                2 => commands.push(set_variable(2 + number / 9, number * 3 - 90)),
                4 => commands.push(command(C::CALL_EVENT, &[0, 1, 0])),
                5 | 8 => commands.push(wait(1)),
                _ => {}
            }
        }
        let options: &[_] = match seed % 3 {
            0 => &["--patch-dynrpg", "--patch-maniac"],
            _ => DYNRPG,
        };
        compare_with_original(&Case {
            frames: 300,
            pixels: Some(2),
            options,
            files: images(),
            ..Case::new(
                &format!("dynrpg-random-{seed}"),
                &database,
                vec![map_with(vec![once(1, commands)])],
            )
        });
    }
}

/// `@easyrpg_output error` ends the game.
#[test]
fn an_error_ends_the_game() {
    let commands = comments(&["@easyrpg_output error, \"The $1\", end"]);
    let database = database();
    let game = compare_with_original(&Case {
        options: DYNRPG,
        ..Case::new(
            "dynrpg-error",
            &database,
            vec![map_with(vec![once(1, commands)])],
        )
    });
    assert_eq!(game.report.error.as_deref(), Some("The end"));
}

/// Without DynRPG only the functions of the player itself work, and other lines of a comment
/// can begin with one.
#[test]
fn functions_without_the_patch() {
    let texts = [
        "@easyrpg_add 1, 2, 4",
        "@easyrpg_add 2, 2\n, 4\n@easyrpg_add 3, 5\n\n@easyrpg_add 4, 5",
        "Note\n@easyrpg_add 5, 5\n, 6",
        "@dynparams_add_param 6, 3",
        "@dynparams_overwrite_next",
        "@easyrpg_xxx 3",
        "@call easyrpg_add, 6, 7",
        "@easyrpg_output info, \"$1\",\nshown",
    ];
    let database = menu_database(2003);
    for options in [&["--patch-easyrpg"][..], &[]] {
        let commands = [comments(&texts), vec![set_variable(9, 1)]].concat();
        let game = compare_with_original(&Case {
            pixels: Some(2),
            options,
            files: images(),
            ..Case::new(
                "easyrpg-calls",
                &database,
                vec![map_with(vec![once(1, commands)])],
            )
        });
        let values = [1, 2, 3, 4, 5, 6, 9].map(|id| game.variables.get(id));
        match options {
            [] => assert_eq!(values, [0, 0, 0, 0, 0, 0, 1]),
            _ => assert_eq!(values, [6, 6, 5, 5, 11, 0, 1]),
        }
    }
}

/// The settings of a plugin that the original does not have either way
fn dyn_params(settings: &str) -> (&'static str, Vec<u8>) {
    ("DynRPG.ini", format!("[DynParams]\r\n{settings}").into())
}

/// Every function of DynParams, for messages with choices, pictures, calls and variables.
#[test]
fn rewritten_commands() {
    let choice =
        |indent, option, text: &str| text_command(C::SHOW_CHOICE_OPTION, indent, text, &[option]);
    let choices = vec![
        text_command(C::SHOW_CHOICE, 0, "a/b/c", &[1]),
        choice(0, 0, "a"),
        count_in(1, 11),
        text_command(C::SHOW_CHOICE, 1, "n/m", &[1]),
        choice(1, 0, "n"),
        count_in(2, 12),
        choice(1, 1, "m"),
        text_command(C::SHOW_CHOICE_END, 1, "", &[]),
        choice(0, 1, "b"),
        count_in(1, 13),
        choice(0, 2, "c"),
        text_command(C::SHOW_CHOICE_END, 0, "", &[]),
    ];
    let set_line = |line: i32, text: &str| {
        comment(&format!(
            "@dynparams_message_line_append_string {line}, \"{text}\""
        ))
    };
    let overwrite = || comment("@dynparams_overwrite_next");
    let commands = [
        // Messages, and lines that are missing or wrong
        set_line(1, "Level "),
        comments(&[
            "@dynparams_message_line_append_number 1, 5",
            "@dynparams_message_line_append_string 2, \"a \"\"quoted\"\" word\"",
            "@dynparams_message_line_append_string 5, \"ignored\"",
            "@dynparams_message_line_append_number 0, x",
            "@dynparams_message_line_append_number 4",
            "@dynparams_message_line_append_string",
            "@dynparams_choice_case_append_string 2, \"Bomb (\"",
            "@dynparams_choice_case_append_number 2, 3",
            "@dynparams_choice_case_append_string 2, \")\"",
            "@dynparams_choice_case_append_string 0, \")\"",
            "@dynparams_choice_case_append_number V1, V1",
            "@dynparams_choice_case_append_number 7, x7",
            "@dynparams_list_params",
        ]),
        overwrite(),
        vec![message("line 1"), line("line 2"), line("line 3")],
        choices.clone(),
        // The choices alone, with their text and parameter
        comments(&[
            "@dynparams_append_string A new text ",
            "@dynparams_append_string \"as it\"\nis, V1",
            "@dynparams_append_string",
            "@dynparams_append_string ",
            "@dynparams_append_number 77",
            "@dynparams_choice_case_append_string 1, \"First\"",
            "@dynparams_add_param 1, 3",
            "@dynparams_list_params",
        ]),
        overwrite(),
        choices,
        // The place of a parameter counts up
        comments(&[
            "@dynparams_set_index 2",
            "@dynparams_add_param 8",
            "@dynparams_add_param 9",
            "@dynparams_add_param 6, V1",
            "@dynparams_add_param 0, 1",
            "@dynparams_add_param 9, 1",
            "@dynparams_add_param -1, x",
            "@dynparams_add_param x, y",
            "@dynparams_set_index",
            "@dynparams_add_param",
            "@dynparams_set_index 6",
            "@dynparams_add_param 21",
        ]),
        overwrite(),
        vec![set_variable(1, 5), wait(2)],
        // Nothing is left of it
        comments(&["@dynparams_add_param 6, 9", "@dynparams_overwrite_next"]),
        comments(&["@dynparams_clear_params"]),
        vec![set_variable(2, 5), wait(1)],
        // A command that ends the event, and one behind an end
        comments(&["@dynparams_add_param 31"]),
        overwrite(),
        vec![command(C::END_BRANCH, &[]), set_variable(3, 5)],
        // An event that is called
        comments(&["@dynparams_add_param 2, 2", "@dynparams_unknown"]),
        overwrite(),
        vec![command(C::CALL_EVENT, &[0, 1, 0]), wait(1)],
        // The wait itself, in the middle of which nothing changes any more
        comments(&["@dynparams_add_param 1, 15"]),
        overwrite(),
        vec![wait(1), count(14), wait(1), count(14)],
    ];
    let mut database = menu_database(2003);
    database.commonevents = vec![
        common_event(1, CommonEvent::TRIGGER_CALL, 0, vec![count(15)]),
        common_event(2, CommonEvent::TRIGGER_CALL, 0, vec![count(16)]),
    ];
    let commands = commands.concat();
    for (trigger, settings) in [
        (P::TRIGGER_AUTO_START, "DebugLog=1"),
        (P::TRIGGER_PARALLEL, "DebugLog=0"),
        (P::TRIGGER_AUTO_START, "Enabled=0"),
    ] {
        let mut files = images();
        files.push(dyn_params(settings));
        let mut commands = commands.clone();
        commands.push(command(C::ERASE_EVENT, &[]));
        let game = compare_with_original(&Case {
            frames: 700,
            pixels: Some(2),
            options: DYNRPG,
            keys: |frame| match frame % 40 {
                10 | 20 | 30 => vec![Button::Decision],
                5 => vec![Button::Down],
                _ => vec![],
            },
            files,
            ..Case::new(
                "dynparams",
                &database,
                vec![map_with(vec![event(1, 3, 0, trigger, commands)])],
            )
        });
        assert_eq!(game.variables.get(14), 2);
        let has_plugin = settings != "Enabled=0";
        assert_eq!(game.variables.get(8), if has_plugin { 21 } else { 0 });
        assert_eq!(game.variables.get(16), i32::from(has_plugin));
    }
}

/// A game that is saved while a changed command runs has it in its file, and it does not come
/// back. The rest of the message is changed in the file too.
#[test]
fn saved_with_a_changed_command() {
    let commands = [
        comments(&["@dynparams_message_line_append_number 1, 5"]),
        comments(&["@dynparams_message_line_append_number 2, 6"]),
        comments(&["@dynparams_overwrite_next"]),
        vec![message("one"), line("two")],
        comments(&["@dynparams_add_param 1, 20", "@dynparams_overwrite_next"]),
        vec![wait(1), count(1)],
        comments(&["@dynparams_append_number 3"]),
        vec![wait(5), command(C::JUMP_TO_LABEL, &[1])],
        // The start of the page has gone meanwhile
        comments(&["@dynparams_overwrite_next"]),
    ];
    let mut commands = commands.concat();
    commands.insert(0, command(C::LABEL, &[1]));
    let database = menu_database(2003);
    let map = map_with(vec![event(1, 3, 0, P::TRIGGER_PARALLEL, commands)]);
    let case = Case {
        frames: 400,
        options: DYNRPG,
        keys: |frame| match frame % 30 {
            0 => vec![Button::Decision],
            _ => vec![],
        },
        files: images(),
        ..Case::new("dynparams-saved", &database, vec![map])
    };
    for game in save_and_go_on(&case, &[65, 100, 160, 230]) {
        assert!(game.variables.get(1) > 0);
    }
}

/// The commands that run go to a file. It begins anew with each start of the game.
#[test]
fn recorded_commands() {
    let commands = [
        comments(&["@dynparams_start_record", "@dynparams_add_param 6, 3"]),
        comments(&["@dynparams_overwrite_next"]),
        vec![set_variable(1, 5), wait(1)],
        vec![text_command(
            C::PLAY_BGM,
            0,
            "no \u{e9} file",
            &[1, 2, 3, 4],
        )],
        vec![command(C::CALL_EVENT, &[0, 1, 0])],
        comments(&["@dynparams_stop_record"]),
        vec![set_variable(2, 5)],
        comments(&["@dynparams_start_record"]),
        vec![wait(1)],
    ];
    let mut database = database();
    database.commonevents = vec![common_event(
        1,
        CommonEvent::TRIGGER_CALL,
        0,
        vec![count(15)],
    )];
    let old = ("DynPlugins/DynParamsRecord.txt", b"older".to_vec());
    for files in [vec![], vec![old]] {
        compare_with_original(&Case {
            options: DYNRPG,
            files,
            ..Case::new(
                "dynparams-record",
                &database,
                vec![map_with(vec![once(1, commands.concat())])],
            )
        });
    }
}

/// All settings of the clock. The variables are not in the order of the original.
const CLOCK: &str = "[game_clock]
SessionStart=11
SessionCurrent=12
SessionSecs=13
PlaytimeSecs=14
PlaytimeHH=15
PlaytimeMM=16
PlaytimeSS=17
RestartTrigger=18
ForegroundVar=19
BackgroundVar=20
ForegroundImage=Picture\\front.png
ForegroundImage1=front2
ForegroundImage3=Picture\\missing.png
BackgroundImage=Picture/back.BMP
BackgroundImage2=
BackgroundImage3=Picture\\wide
TimeTextDisplay=Time $A
";

fn clock_files(settings: &str) -> Vec<(&'static str, Vec<u8>)> {
    const PALETTE: [[u8; 3]; 4] = [[255, 0, 255], [200, 40, 10], [10, 220, 60], [5, 30, 250]];
    let image =
        |width, height, size| Image::new(width, height, &PALETTE, |x, y| (x / size + y / size) % 4);
    let mut files = images();
    files.push(("DynRPG.ini", settings.replace('\n', "\r\n").into()));
    files.push(("Picture/front.png", image(90, 100, 9).png()));
    files.push(("front2.png", image(30, 30, 3).png()));
    files.push(("Picture/back.bmp", image(320, 240, 16).bmp()));
    files.push(("Picture/wide.png", image(400, 100, 40).png()));
    files
}

/// Opens the menu and goes into it and back again and again.
fn menus(frame: i32) -> Vec<Button> {
    match frame % 90 {
        10 | 70 | 80 => vec![Button::Cancel],
        50 => vec![Button::Decision],
        _ => vec![],
    }
}

/// The clock in the menu and in variables: the time runs, events change it and its images.
#[test]
fn clock_of_the_game() {
    // An event whose second page waits for a time. Nobody notices that it has come before an
    // event changes a variable
    let page = |id, variable_id, variable_value, count_id| P {
        id,
        trigger: P::TRIGGER_PARALLEL,
        condition: EventPageCondition {
            flags: lcf::EventPageConditionFlags {
                variable: id > 1,
                ..Default::default()
            },
            variable_id,
            variable_value,
            compare_operator: 1,
            ..Default::default()
        },
        event_commands: vec![count(count_id), wait(10)],
        ..Default::default()
    };
    let waits = |id, variable, value| Event {
        id,
        x: id,
        y: 5,
        pages: vec![page(1, 1, 0, id + 30), page(2, variable, value, id + 40)],
        ..Default::default()
    };
    let changes = [
        // Images that are there, missing and not named, more than an hour, and the start of the
        // session itself
        [(19, 1), (20, 1)],
        [(18, 3595), (20, 3)],
        [(19, 3), (18, 360_000)],
        [(20, 2), (19, 0)],
        [(18, 9_999_999), (20, 0)],
        [(18, -5), (11, -100)],
    ];
    let commands = { changes.iter() }
        .flat_map(|pair| {
            let [a, b] = pair.map(|(id, value)| set_variable(id, value));
            [wait(5), a, b]
        })
        .collect();
    let events = vec![
        once(1, commands),
        waits(2, 17, 2),
        waits(3, 11, 3),
        waits(4, 14, 3595),
    ];
    for (ldb_id, options) in [(2000, DYNRPG), (2003, DYNRPG)] {
        let database = menu_database(ldb_id);
        let game = compare_with_original(&Case {
            frames: 1000,
            pixels: Some(1),
            keys: menus,
            options,
            files: clock_files(CLOCK),
            ..Case::new("clock", &database, vec![map_with(events.clone())])
        });
        assert!(game.variables.get(12) > 15);
    }
}

/// For a game on a larger screen: the images belong to the area of the menu.
const LARGE: &str = "[game_clock]
ForegroundImage=front2
BackgroundImage=Picture/wide.PNG
";

/// Only the library, a section without settings, which is none, turned off, with IDs that do
/// not exist, and on a larger screen
#[test]
fn clocks_with_other_settings() {
    let wrong = "[Game_Clock]\nPlaytimeHH=-3\nPlaytimeMM=99999\nPlaytimeSS=x\n\
                 SessionStart=0x5\nForegroundImage=.png\nTimeTextDisplay=\u{e9}\u{ac00}\n";
    let cases = [
        ("[game_clock]\n", false, false),
        ("[game_clock]\n", true, true),
        ("[game_clock]\nEnabled=0\nPlaytimeSecs=3\n", true, false),
        ("[game_clock]\nEnabled=Yes\n", false, true),
        (wrong, false, true),
        (LARGE, false, true),
    ];
    let database = menu_database(2003);
    for (settings, has_library, is_on) in cases {
        let mut files = clock_files(settings);
        if has_library {
            files.push(("dynplugins/GAME_CLOCK.dll", b"MZ".to_vec()));
        }
        if settings == LARGE {
            files.push(("EasyRPG.ini", b"[Game]\nFakeResolution=1\n".to_vec()));
            files.push(screen_of_size(416, 288));
        }
        let game = compare_with_original(&Case {
            frames: 200,
            pixels: Some(1),
            keys: menus,
            options: DYNRPG,
            files,
            ..Case::new("clocks", &database, vec![map_with(vec![])])
        });
        let plugins = &game.dynrpg.plugins;
        let has_clock = plugins.iter().any(|p| matches!(p, Plugin::GameClock(_)));
        assert_eq!(has_clock, is_on, "{settings} {has_library}");
    }
}

/// From the title and back to it, and then the saved game: the clock goes on from its time.
#[test]
fn clock_of_a_saved_game() {
    let mut database = menu_database(2003);
    // Save and items
    database.system.menu_commands = vec![4, 1];
    let commands = comments(&["@easyrpg_add 18, 70, 5"]);
    let game = compare_with_original(&Case {
        frames: 480,
        title: true,
        pixels: Some(1),
        keys: |frame| match frame {
            // New game, menu, save, first file
            90 | 140 | 170 => vec![Button::Decision],
            110 => vec![Button::Cancel],
            // Leave it, load the file
            210 | 220 => vec![Button::Down],
            230 | 250 => vec![Button::Decision],
            245 => vec![Button::Up],
            // Continue, which is chosen as there is a saved game, and its first file
            350 | 390 => vec![Button::Decision],
            // The menu again
            420 => vec![Button::Cancel],
            _ => vec![],
        },
        options: DYNRPG,
        files: clock_files(CLOCK),
        ..Case::new(
            "clock-saved",
            &database,
            vec![map_with(vec![once(1, commands)])],
        )
    });
    assert_eq!(game.system.data.save_slot, 1);
    assert_eq!(game.scenes.shown, SceneKind::Menu);
}

/// `Save01.dyn` with these names and data
fn plugin_file(chunks: &[(&str, &[u8])]) -> Vec<u8> {
    let mut file = b"DYNSAVE1".to_vec();
    for part in chunks
        .iter()
        .flat_map(|(name, data)| [name.as_bytes(), data])
    {
        file.extend((part.len() as u32).to_le_bytes());
        file.extend(part);
    }
    file
}

/// Games with files that are whole, damaged or too short, or without one
#[test]
fn files_of_plugins() {
    let all: &[(&str, &[u8])] = &[
        ("game_clock", b"not used"),
        ("EasyRpgPlugin", &[42, 3, 0, 0]),
        ("Unknown", b"EasyRpgPlugin"),
        ("DynParams", b""),
        // Less than a number. The start of a name is enough
        ("EasyRpg", &[1, 2, 3]),
        ("EasyRpgPlugin\0 of another one", &[1]),
        ("EasyRpgPlugin 2", &[1]),
        ("EasyRpgPlugin", b""),
        ("", &[9]),
    ];
    let whole = plugin_file(all);
    let short = |length: usize| Some(whole[..length].to_vec());
    let name = "Save01.dyn";
    let mut endless = plugin_file(&[("EasyRpgPlugin", b"1")]);
    endless.extend([255; 9]);
    let files = [
        (name, None),
        (name, Some(whole.clone())),
        ("SAVE01.Dyn", Some(whole.clone())),
        (name, Some(vec![])),
        (name, Some(b"DYNSAVE".to_vec())),
        (name, Some(b"DYNSAVE2".to_vec())),
        (name, short(8)),
        // In the name of the second plugin, and between it and its data
        (name, short(8 + 26 + 10)),
        (name, short(8 + 26 + 17)),
        (name, short(8 + 26 + 19)),
        (name, short(8 + 26 + 23)),
        (name, Some(endless)),
    ];
    let database = menu_database(2003);
    let commands = vec![wait(1), set_variable(18, 100), wait(9), count(1)];
    let loops = event(1, 1, 0, P::TRIGGER_PARALLEL, commands);
    let case = Case {
        frames: 170,
        pixels: Some(2),
        options: DYNRPG,
        files: clock_files(CLOCK),
        ..Case::new("dyn", &database, vec![map_with(vec![loops])])
    };
    let save = save_at(&case, &[65]).remove(0);
    for (number, (name, file)) in files.into_iter().enumerate() {
        let mut case = Case {
            name: &format!("dyn-{number}"),
            load: Some(save.clone()),
            pixels: Some(66),
            ..case.clone()
        };
        case.files.extend(file.map(|file| (name, file)));
        compare_with_original(&case);
    }
}
