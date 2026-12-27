//! Games with scripts, compared with the original, which needs a keyboard for them.

use super::*;
use crate::engine::input::Button;
use crate::engine::output::{self, Level};
use crate::engine::testing::*;
use crate::files::{GameFiles, View};
use crate::lcf::{EventCommand, EventPage};

const KEY_PATCH: &[&str] = &["--patch-key-patch"];

type Files<'a> = Vec<(&'a str, Vec<u8>)>;

fn play_script(name: &str) -> EventCommand {
    text_command(EventCommand::PLAY_SOUND, 0, name, &[100, 100, 50])
}

/// Asks for the ticks of the music.
fn ask(variable_id: i32) -> EventCommand {
    let parameters = [0, variable_id, variable_id, 0, 7, 8, 0];
    command(EventCommand::CONTROL_VARS, &parameters)
}

/// Sections one after the other. Each has a command and names the next.
fn script(sections: &[&str]) -> Vec<u8> {
    let mut text = String::new();
    for (number, section) in sections.iter().enumerate() {
        let name = match number {
            0 => "Execute".to_owned(),
            number => number.to_string(),
        };
        text += &format!("[{name}]\r\n{}\r\n", section.replace(' ', "\r\n"));
        if number + 1 < sections.len() {
            text += &format!("next={}\r\n", number + 1);
        }
    }
    text.into_bytes()
}

fn play(
    name: &str,
    trigger: i32,
    commands: Vec<EventCommand>,
    files: Files,
    raw_input: &str,
) -> Game {
    let database = database();
    let map = map_with(vec![event(1, 1, 1, trigger, commands)]);
    compare_with_original(&Case {
        frames: 200,
        options: KEY_PATCH,
        files,
        raw_input,
        ..Case::new(name, &database, vec![map])
    })
}

#[test]
fn answers_come_in_the_place_of_ticks() {
    let files = vec![
        (
            "Sound/three.script.wav",
            script(&[
                "Action=MidiTickFunction Command=OUTPUT",
                "Action=AddOutput Value=7",
                "Action=Unknown Value=9",
                "ACTION=addoutput VALUE=-12x",
                "Action=AddOutput Value=none",
            ]),
        ),
        (
            "Sound/clear.script.wav",
            script(&[
                "Action=AddOutput Value=5",
                "Action=MidiTickFunction Value=clear",
                "Action=MidiTickFunction Value=other",
                "Action=AddOutput Value=3",
            ]),
        ),
        (
            "Sound/ticks.script.wav",
            script(&["Action=MidiTickFunction Command=original"]),
        ),
        // Only the lower case ending makes a script
        (
            "Sound/four.SCRIPT.wav",
            script(&["Action=AddOutput Value=4"]),
        ),
        ("Sound/Saves.script.wav", vec![]),
    ];
    let mut commands = vec![ask(1), play_script("three.script")];
    commands.extend((2..=6).map(ask));
    commands.push(play_script("clear.script"));
    commands.push(play_script("missing.script"));
    commands.push(play_script("four.SCRIPT"));
    commands.extend([ask(7), ask(8), play_script("THREE.script"), ask(9)]);
    commands.extend([play_script("ticks.script"), ask(10)]);
    commands.extend([
        play_script("Saves.script"),
        ask(11),
        ask(12),
        ask(13),
        ask(14),
    ]);
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let game = play(
        "ineluki-answers",
        EventPage::TRIGGER_PARALLEL,
        commands,
        files,
        "",
    );
    let answers: Vec<i32> = (1..=14).map(|id| game.variables.get(id)).collect();
    assert_eq!(answers, [0, 0, -12, 7, -1, -1, 3, -1, 0, 0, 0, -12, 7, -1]);
}

/// The scripts that a game has at its start
#[test]
fn scripts_of_the_autorun_list() {
    let add = |value: i32| {
        script(&[
            "Action=MidiTickFunction Command=Output",
            &format!("Action=AddOutput Value={value}"),
        ])
    };
    let commands: Vec<_> = (1..=4).map(ask).chain([wait(100)]).collect();
    for (name, list, expected) in [
        (
            "ineluki-autorun",
            &b"\r\nsound\\ONE.script.wav\nmissing\n\nDeep/Path/two.script\r"[..],
            [2, 1, -1, -1],
        ),
        // With a file that is there twice nothing runs
        (
            "ineluki-twice",
            b"Sound/one.script.wav\nDeep/Path/two.script\nSound\\one.script.wav",
            [0; 4],
        ),
        // The same file under another name counts
        (
            "ineluki-names",
            b"Sound/one.script.wav\nsound/one.script.wav",
            [1, 1, -1, -1],
        ),
        ("ineluki-empty", b"", [0; 4]),
    ] {
        let files = vec![
            ("autorun.script", list.to_vec()),
            ("Sound/one.script.wav", add(1)),
            ("Deep/Path/Two.Script", add(2)),
        ];
        let trigger = EventPage::TRIGGER_PARALLEL;
        let game = play(name, trigger, commands.clone(), files, "");
        assert_eq!(
            [1, 2, 3, 4].map(|id| game.variables.get(id)),
            expected,
            "{name}"
        );
    }
}

/// After the way back to the title everything begins again, with the list.
#[test]
fn a_new_title_runs_the_list_again() {
    let database = database();
    let commands = vec![
        ask(1),
        ask(2),
        play_script("add.script"),
        play_script("add.script"),
        wait(100),
        command(EventCommand::RETURNTO_TITLE_SCREEN, &[]),
    ];
    let map = map_with(vec![event(
        1,
        1,
        1,
        EventPage::TRIGGER_AUTO_START,
        commands,
    )]);
    let add = script(&[
        "Action=MidiTickFunction Command=Output",
        "Action=AddOutput Value=8",
    ]);
    let game = compare_with_original(&Case {
        title: true,
        // The keys come by the counter of frames, which each game and each title begins again.
        // The second one is for the second title, and the limit ends the second game.
        frames: 760,
        keys: |frame| match frame {
            80 | 750 => vec![Button::Decision],
            _ => vec![],
        },
        options: KEY_PATCH,
        files: vec![
            ("autorun.script", b"Sound/add.script.wav".to_vec()),
            ("Sound/add.script.wav", add),
        ],
        ..Case::new("ineluki-title", &database, vec![map])
    });
    assert_eq!([1, 2].map(|id| game.variables.get(id)), [8, -1]);
}

/// Every name of a key, down and up, with two answers for some, and cheats
#[test]
fn keys_and_cheats() {
    let mut sections = vec![
        "Action=EnableKeySupport Enable=TRUE".to_owned(),
        "Action=MidiTickFunction Command=Output".to_owned(),
    ];
    for (number, (name, _)) in KEYS.iter().enumerate() {
        // A space would be a new line in these scripts
        let name = name.replace(' ', "_");
        sections.push(format!(
            "Action=RegisterKeyDownEvent Key={name} Value={}",
            number + 100
        ));
        sections.push(format!(
            "Action=RegisterKeyUpEvent Key={name} Value={}",
            number + 200
        ));
    }
    sections.push("Action=RegisterKeyDownEvent Key=A Value=300".into());
    sections.push("Action=RegisterKeyUpEvent Key=(lwin) Value=301".into());
    for (code, value) in [
        ("abc", 401),
        ("AB(1", 402),
        ("aab", 403),
        ("ü", 404),
        ("", 405),
    ] {
        sections.push(format!(
            "Action=RegisterCheatEvent Cheat={code} Value={value}"
        ));
    }
    let sections: Vec<&str> = sections.iter().map(String::as_str).collect();
    let keys = String::from_utf8(script(&sections))
        .unwrap()
        .replace('_', " ");
    let off = script(&["Action=EnableKeySupport Enable=false"]);
    let files = vec![
        ("Sound/keys.script.wav", keys.into_bytes()),
        ("Sound/off.script.wav", off),
    ];

    // All keys one after the other
    let mut raw_input = String::new();
    for (frame, (_, key)) in (50..).step_by(2).zip(KEYS) {
        raw_input += &format!("{frame} 0,0 {}\n", key.name());
    }
    // The cheats: with keys that are still down, with a wrong one, after a break
    let cheats = [
        "A", "A B", "B C", "", "A", "", "B", "X", "C", "", "A", "B", "LEFT", "N1", "A", "A B", "C",
    ];
    for (frame, keys) in (180..).step_by(3).zip(cheats) {
        raw_input += &format!("{frame} 0,0 {keys}\n");
    }
    let counted = |id| {
        // How many answers there were, and all of them in one number
        [
            ask(1),
            command(EventCommand::CONTROL_VARS, &[0, id, id, 3, 0, 3, 0]),
            command(EventCommand::CONTROL_VARS, &[0, id, id, 1, 1, 1, 0]),
            command(EventCommand::CONTROL_VARS, &[0, id, id, 5, 0, 1_000_003, 0]),
        ]
    };
    let mut commands = vec![play_script("keys.script")];
    // For ever: the event starts again only at its end
    commands.push(command(EventCommand::LOOP, &[]));
    for id in 2..=4 {
        commands.extend(counted(id));
    }
    commands.push(wait(0));
    commands.push(command(EventCommand::END_LOOP, &[]));
    let trigger = EventPage::TRIGGER_PARALLEL;
    let game = play(
        "ineluki-keys",
        trigger,
        commands.clone(),
        files.clone(),
        &raw_input,
    );
    assert_ne!(game.variables.get(3), 0);
    // Without the support nothing comes
    commands.insert(1, play_script("off.script"));
    let game = play("ineluki-no-keys", trigger, commands, files, &raw_input);
    assert!(game.ineluki.output.is_empty());
}

#[test]
fn the_mouse_needs_its_support() {
    let position = "Action=GetMousePosition";
    let files = vec![
        (
            "Sound/on.script.wav",
            script(&[
                "Action=MidiTickFunction Command=Output",
                "Action=EnableMouseSupport Enable=True ID=-77 Automatic=true",
                "Action=SetMouseAsReturn Value=left",
                "Action=SetMouseAsReturn Value=nobody",
                "Action=SetMouseWheelAsKeys Value=UpDown",
                "Action=SetMouseWheelAsKeys Value=",
                position,
            ]),
        ),
        (
            "Sound/ask.script.wav",
            script(&[
                "Action=AddOutput Value=1",
                position,
                "Action=AddOutput Value=2",
            ]),
        ),
        (
            "Sound/off.script.wav",
            script(&["Action=EnableMouseSupport", "Action=SetDebugLevel Level=3"]),
        ),
    ];
    let mut commands = vec![play_script("ask.script"), play_script("on.script"), wait(2)];
    commands.extend((1..=5).map(ask));
    commands.push(play_script("ask.script"));
    commands.extend((6..=11).map(ask));
    commands.extend([play_script("off.script"), play_script("ask.script")]);
    commands.extend((12..=13).map(ask));
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let raw_input = "1 5,6\n50 -3,240\n60 199,201\n";
    let trigger = EventPage::TRIGGER_PARALLEL;
    let game = play("ineluki-mouse", trigger, commands, files, raw_input);
    let answers: Vec<i32> = (1..=13).map(|id| game.variables.get(id)).collect();
    assert_eq!(answers[0], -77);
    assert_eq!(answers[4..6], [1, 2]);
    assert_eq!(answers[11..], [1, -1]);
}

/// The mouse moves in every frame. The first one of a scene still has the place before it.
#[test]
fn the_mouse_in_the_first_frame() {
    let files = vec![(
        "Sound/ask.script.wav",
        script(&[
            "Action=MidiTickFunction Command=Output",
            "Action=EnableMouseSupport Enable=True ID=5",
            "Action=GetMousePosition",
        ]),
    )];
    let mut commands = Vec::new();
    for first in [1, 5, 9] {
        commands.push(play_script("ask.script"));
        commands.extend((first..first + 4).map(ask));
        commands.push(wait(0));
        if first == 5 {
            commands.push(command(EventCommand::OPEN_MAIN_MENU, &[]));
        }
    }
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let raw_input: String = (1..600)
        .map(|frame| format!("{frame} {frame},{}\n", 1000 - frame))
        .collect();
    let database = database();
    let map = map_with(vec![event(1, 1, 1, EventPage::TRIGGER_PARALLEL, commands)]);
    let game = compare_with_original(&Case {
        frames: 200,
        keys: taps,
        options: KEY_PATCH,
        files,
        raw_input: &raw_input,
        ..Case::new("ineluki-first-frame", &database, vec![map])
    });
    let places = [1, 5, 9].map(|id| game.variables.get(id + 1) + game.variables.get(id + 2));
    assert_eq!(places, [1000; 3]);
}

#[test]
fn a_script_ends_the_game() {
    for (program, ends) in [
        ("exitgame.exe", true),
        ("taskkill", true),
        ("SaveCount.dat", false),
        ("notepad", false),
        ("ExitGame", false),
    ] {
        let end = script(&[
            &format!("Action=ExecProgram Command={program}"),
            "Action=MciCommand Command=play",
            "Action=WriteToLog Text=Hello",
        ]);
        let commands = vec![
            play_script("end.script"),
            wait(1),
            set_variable(1, 1),
            wait(100),
        ];
        let files = vec![("Sound/end.script.wav", end)];
        let trigger = EventPage::TRIGGER_PARALLEL;
        let game = play("ineluki-exit", trigger, commands, files, "");
        assert_eq!(game.variables.get(1) == 0, ends, "{program}");
    }
}

/// A game in a folder of its own
fn game_in(folder: &TestFolder, files: &[(&str, &[u8])]) -> Game {
    for (path, content) in files {
        let path = folder.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut game = game(Vec::new());
    let view = View::disk(None).enter(folder.0.to_str().unwrap()).unwrap();
    game.files = GameFiles::new(view);
    game
}

#[test]
fn what_the_screen_says() {
    let folder = TestFolder::new("ineluki-log");
    let everything = script(&[
        "Action=WriteToLog Text=Hello",
        "Action=Execute",
        "",
        "Action=EnableKeySupport Enable=true",
        "Action=EnableKeySupport Enable=true",
        "Action=EnableKeySupport Enable=1",
        "Action=EnableMouseSupport Enable=true ID=4",
        "Action=SetMouseAsReturn Value=x",
        "Action=SetMouseWheelAsKeys Value=left",
        "Action=EnableMouseSupport",
        "Action=ExecProgram Command=a.exe",
        "Action=MciCommand Command=b",
    ]);
    let files = [
        ("Sound/All.script.wav", everything.as_slice()),
        ("autorun.script", b"nothing"),
    ];
    let mut game = game_in(&folder, &files);
    output::take_messages();
    execute(&mut game, "all.script");
    execute(&mut game, "none.script");
    autorun(&mut game);
    let expected = [
        (Level::Info, "Hello"),
        (
            Level::Warning,
            "Ineluki: Invalid value for setMouseAsReturn",
        ),
        (
            Level::Warning,
            "Ineluki: Invalid value for setMouseWheelAsKeys",
        ),
        (Level::Warning, "Ineluki ExecProgram a.exe: Not supported"),
        (Level::Warning, "Ineluki MciProgram b: Not supported"),
    ];
    let messages = output::take_messages();
    let messages: Vec<_> = messages
        .iter()
        .map(|one| (one.level, one.text.as_str()))
        .collect();
    assert_eq!(messages, expected);
}

/// The original never comes to an end here, or needs more and more memory.
#[test]
fn scripts_without_an_end() {
    let folder = TestFolder::new("ineluki-endless");
    let circle = b"[Execute]\nAction=AddOutput\nValue=1\nNext=Again\n\
                   [again]\nAction=AddOutput\nValue=2\nNext=EXECUTE\n";
    let register = b"[Execute]\nAction=RegisterKeyDownEvent\nKey=a\nValue=1\n";
    let files = [
        ("Sound/circle.script.wav", &circle[..]),
        ("Sound/register.script.wav", register),
    ];
    let mut game = game_in(&folder, &files);
    execute(&mut game, "circle.script");
    assert_eq!(game.ineluki.output, [1, 2]);
    for value in 3..MAX_OUTPUT as i32 + 3 {
        game.ineluki.add_output(value);
    }
    assert!(game.ineluki.output.len() <= MAX_OUTPUT);
    assert_eq!(game.ineluki.output.last(), Some(&(MAX_OUTPUT as i32 + 2)));
    for _ in 0..MAX_KEYS + 5 {
        execute(&mut game, "register.script");
    }
    assert_eq!(game.ineluki.keys_down.len(), MAX_KEYS);
}

/// The names of sections can have letters of the encoding of the game.
#[test]
fn sections_in_another_encoding() {
    let script = b"[execute]\naction=addoutput\nvalue=1\nnext=N\xe4chster\n\
                   [n\xe4chster]\naction=addoutput\nvalue=2";
    let commands = parse(&Ini::parse(script));
    assert!(matches!(
        commands[..],
        [Command::AddOutput(1), Command::AddOutput(2)]
    ));
}

/// The original runs them.
#[test]
fn no_script_comes_from_outside() {
    let folder = TestFolder::new("ineluki-outside");
    let script = b"[Execute]\nAction=AddOutput\nValue=1\n";
    let list = b"..\\outside.script.wav\n/Sound/../../outside.script.wav\nSound\\..\\in.script\n";
    let files = [
        ("outside.script.wav", &script[..]),
        ("game/in.script", script),
        ("game/autorun.script", list),
    ];
    let mut game = game_in(&folder, &files);
    let view = game.files.folder().enter("game").unwrap();
    game.files = GameFiles::new(view);
    autorun(&mut game);
    assert_eq!(game.ineluki.output, [1]);
    execute(&mut game, "../../outside.script");
    assert_eq!(game.ineluki.output, [1]);
}
