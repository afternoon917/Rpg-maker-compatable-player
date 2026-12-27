//! Ineluki's KeyPatch: scripts in the place of sound effects that ask for keys and answer with
//! numbers. `src/game_ineluki.cpp`. Its files `.link` with the path of a sound are read in
//! `system.rs`.
//!
//! The app has a keyboard and touches, but no buttons of a mouse. So nothing comes of the two
//! commands that let these stand for keys.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::game::Game;
use super::input::Button;
use super::keys::{Key, KeySet};
use super::{output, system};
use crate::files::path;
use crate::text::{Ini, atoi, read_line};

/// So many answers wait at most, and so many keys can be asked for: scripts run as often as
/// a game likes, and the original keeps everything until its memory is full.
const MAX_OUTPUT: usize = 1 << 20;
const MAX_KEYS: usize = 1 << 16;

/// `Game_Ineluki`
#[derive(Default)]
pub struct Ineluki {
    /// The scripts that ran, by their path in the folder of the game
    scripts: HashMap<String, Rc<[Command]>>,
    /// `OutputMode::Output`: answers take the place of the ticks of the music.
    gives_output: bool,
    /// The last one is given first.
    output: Vec<i32>,
    keys_down: Vec<(Key, i32)>,
    keys_up: Vec<(Key, i32)>,
    cheats: Vec<Cheat>,
    key_support: bool,
    mouse_support: bool,
    mouse_id_prefix: i32,
}

/// `CheatItem`: keys one after the other
struct Cheat {
    keys: Vec<Key>,
    value: i32,
    /// How many of them came
    index: usize,
}

/// `InelukiCommand`
enum Command {
    WriteToLog(String),
    ExecProgram(String),
    Mci(String),
    /// In lower case
    MidiTickFunction(Vec<u8>),
    AddOutput(i32),
    EnableKeySupport(bool),
    /// `None` for a key that is not known
    RegisterKeyDown(Option<Key>, i32),
    RegisterKeyUp(Option<Key>, i32),
    EnableMouseSupport {
        is_enabled: bool,
        prefix: i32,
    },
    GetMousePosition,
    SetDebugLevel,
    /// In lower case
    RegisterCheat(Vec<u8>, i32),
    SetMouseAsReturn {
        is_valid: bool,
    },
    SetMouseWheelAsKeys {
        is_valid: bool,
    },
}

/// `key_to_ineluki`. Both events of a shift key have a name of their own.
const KEYS: [(&str, Key); 61] = [
    ("(links)", Key::LEFT),
    ("(rechts)", Key::RIGHT),
    ("(hoch)", Key::UP),
    ("(runter)", Key::DOWN),
    ("a", Key::A),
    ("b", Key::B),
    ("c", Key::C),
    ("d", Key::D),
    ("e", Key::E),
    ("f", Key::F),
    ("g", Key::G),
    ("h", Key::H),
    ("i", Key::I),
    ("j", Key::J),
    ("k", Key::K),
    ("l", Key::L),
    ("m", Key::M),
    ("n", Key::N),
    ("o", Key::O),
    ("p", Key::P),
    ("q", Key::Q),
    ("r", Key::R),
    ("s", Key::S),
    ("t", Key::T),
    ("u", Key::U),
    ("v", Key::V),
    ("w", Key::W),
    ("x", Key::X),
    ("y", Key::Y),
    ("z", Key::Z),
    ("0", Key::N0),
    ("1", Key::N1),
    ("2", Key::N2),
    ("3", Key::N3),
    ("4", Key::N4),
    ("5", Key::N5),
    ("6", Key::N6),
    ("7", Key::N7),
    ("8", Key::N8),
    ("9", Key::N9),
    (".", Key::PERIOD),
    ("(tab)", Key::TAB),
    ("(entf)", Key::DEL),
    ("(ende)", Key::ENDS),
    ("(bildrunter)", Key::PGDN),
    ("(bildhoch)", Key::PGUP),
    ("(pos1)", Key::HOME),
    ("(einfg)", Key::INSERT),
    ("(esc)", Key::ESCAPE),
    ("(enter)", Key::RETURN),
    ("(space)", Key::SPACE),
    ("(backspace)", Key::BACKSPACE),
    ("(strg)", Key::CTRL),
    ("(alt)", Key::ALT),
    ("(capslock)", Key::CAPS_LOCK),
    ("(numlock)", Key::NUM_LOCK),
    ("(scrolllock)", Key::SCROLL_LOCK),
    ("(lshift runter)", Key::LSHIFT),
    ("(rshift runter)", Key::RSHIFT),
    ("(lshift hoch)", Key::LSHIFT),
    ("(rshift hoch)", Key::RSHIFT),
];

fn key_of(name: &[u8]) -> Option<Key> {
    let entry = KEYS.iter().find(|entry| entry.0.as_bytes() == name);
    entry.map(|entry| entry.1)
}

/// The keys of a cheat code, a letter for each. Sic: the first name that begins with a letter
/// counts, so a parenthesis is the left arrow.
fn keys_of_cheat(code: &[u8]) -> Vec<Key> {
    let key = |letter: &u8| KEYS.iter().find(|entry| entry.0.as_bytes()[0] == *letter);
    let keys = code.iter().filter_map(key).map(|entry| entry.1);
    keys.take(MAX_KEYS).collect()
}

/// `Execute`: `name` is the sound effect, a file `.script`.
pub fn execute(game: &mut Game, name: &str) {
    if name.eq_ignore_ascii_case("saves.script") {
        // The script that SaveCount.dat writes. Sic: 1 for any number of savegames
        let has_savegame = i32::from(game.files.save.has_savegame());
        game.ineluki.gives_output = true;
        game.ineluki.add_output(has_savegame);
        return;
    }
    match game.files.find_sound(name) {
        Some(path) => execute_file(game, &path),
        None => output::debug(format_args!("Ineluki: Script {name} not found")),
    }
}

/// `Execute` with the path in the folder of the game
fn execute_file(game: &mut Game, path: &str) {
    let known = game.ineluki.scripts.get(path).cloned();
    let Some(commands) = known.or_else(|| parse_file(game, path)) else {
        return;
    };
    for command in commands.iter() {
        if !run(game, command) {
            return;
        }
    }
}

/// False if the script ends here.
fn run(game: &mut Game, command: &Command) -> bool {
    let state = &mut game.ineluki;
    match command {
        Command::WriteToLog(text) => output::info(format_args!("{text}")),
        Command::ExecProgram(program) => {
            if program.starts_with("exitgame") || program.starts_with("taskkill") {
                game.exit_flag = true;
            } else if !program.starts_with("SaveCount.dat") {
                output::warning(format_args!("Ineluki ExecProgram {program}: Not supported"));
            }
        }
        Command::Mci(program) => {
            output::warning(format_args!("Ineluki MciProgram {program}: Not supported"));
        }
        Command::MidiTickFunction(what) => match what.as_slice() {
            b"original" => state.gives_output = false,
            b"output" => state.gives_output = true,
            b"clear" => state.output.clear(),
            _ => {}
        },
        Command::AddOutput(value) => state.add_output(*value),
        Command::EnableKeySupport(is_enabled) => {
            if state.key_support != *is_enabled {
                output::debug(format_args!(
                    "Ineluki: Key support is now {}",
                    enabled_text(*is_enabled)
                ));
            }
            state.key_support = *is_enabled;
        }
        Command::RegisterKeyDown(key, value) => register(&mut state.keys_down, *key, *value),
        Command::RegisterKeyUp(key, value) => register(&mut state.keys_up, *key, *value),
        Command::EnableMouseSupport { is_enabled, prefix } => {
            if state.mouse_support != *is_enabled {
                output::debug(format_args!(
                    "Ineluki: Mouse support is now {}",
                    enabled_text(*is_enabled)
                ));
            }
            state.mouse_support = *is_enabled;
            state.mouse_id_prefix = *prefix;
        }
        // Sic: without the support the rest of the script does not run
        Command::GetMousePosition
        | Command::SetMouseAsReturn { .. }
        | Command::SetMouseWheelAsKeys { .. }
            if !state.mouse_support =>
        {
            return false;
        }
        Command::GetMousePosition => {
            let input = &game.input;
            let left = i32::from(input.is_pressed(Button::MouseLeft));
            let right = i32::from(input.is_pressed(Button::MouseRight));
            let (x, y) = input.mouse_position;
            for value in [left + 2 * right, y, x, state.mouse_id_prefix] {
                state.add_output(value);
            }
        }
        Command::SetMouseAsReturn { is_valid } => {
            if !is_valid {
                output::warning(format_args!("Ineluki: Invalid value for setMouseAsReturn"));
            }
        }
        Command::SetMouseWheelAsKeys { is_valid } => {
            if !is_valid {
                output::warning(format_args!(
                    "Ineluki: Invalid value for setMouseWheelAsKeys"
                ));
            }
        }
        Command::SetDebugLevel => {}
        Command::RegisterCheat(code, value) => {
            if state.cheats.len() < MAX_KEYS {
                state.cheats.push(Cheat {
                    keys: keys_of_cheat(code),
                    value: *value,
                    index: 0,
                });
            }
        }
    }
    true
}

fn enabled_text(is_enabled: bool) -> &'static str {
    if is_enabled { "Enabled" } else { "Disabled" }
}

fn register(list: &mut Vec<(Key, i32)>, key: Option<Key>, value: i32) {
    if let Some(key) = key
        && list.len() < MAX_KEYS
    {
        list.push((key, value));
    }
}

/// `Parse`: the script, which is kept. `None` if the file cannot be read.
fn parse_file(game: &mut Game, path: &str) -> Option<Rc<[Command]>> {
    let file = game.files.folder().open_exact(path).ok()?;
    let ini = Ini::parse(&file.into_bytes().ok()?);
    output::debug(format_args!("Ineluki: Parsing script {path}"));
    let commands: Rc<[Command]> = parse(&ini).into();
    let scripts = &mut game.ineluki.scripts;
    scripts.insert(path.to_owned(), commands.clone());
    Some(commands)
}

/// Every section has a command and names the next one.
fn parse(ini: &Ini) -> Vec<Command> {
    let mut commands = Vec::new();
    let mut section = b"execute".to_vec();
    // The original does not end for sections in a circle. There are fewer sections than lines
    let mut seen = HashSet::new();
    while !section.is_empty() && seen.insert(section.clone()) {
        commands.extend(parse_section(ini, &section));
        let next = ini.get_in(&section, "next").unwrap_or_default();
        section = next.to_ascii_lowercase();
    }
    commands
}

/// `None` for an unknown command
fn parse_section(ini: &Ini, section: &[u8]) -> Option<Command> {
    let bytes = |name: &str| ini.get_in(section, name).unwrap_or_default();
    let text = |name: &str| String::from_utf8_lossy(bytes(name)).into_owned();
    let lower = |name: &str| bytes(name).to_ascii_lowercase();
    let number = |name: &str| atoi(bytes(name));
    let is_true = |name: &str| bytes(name).eq_ignore_ascii_case(b"true");
    let is_one_of = |values: &[&str]| {
        let value = bytes("value");
        let mut names = values.iter().map(|name| name.as_bytes());
        names.any(|name| value.eq_ignore_ascii_case(name))
    };

    let action = text("action").to_ascii_lowercase();
    Some(match action.as_str() {
        "writetolog" => Command::WriteToLog(text("text")),
        "execprogram" => Command::ExecProgram(text("command")),
        "mcicommand" => Command::Mci(text("command")),
        "miditickfunction" => Command::MidiTickFunction(match lower("command") {
            command if command.is_empty() => lower("value"),
            command => command,
        }),
        "addoutput" => Command::AddOutput(number("value")),
        "enablekeysupport" => Command::EnableKeySupport(is_true("enable")),
        "registerkeydownevent" => Command::RegisterKeyDown(key_of(&lower("key")), number("value")),
        "registerkeyupevent" => Command::RegisterKeyUp(key_of(&lower("key")), number("value")),
        // `automatic` does nothing in the original
        "enablemousesupport" => Command::EnableMouseSupport {
            is_enabled: is_true("enable"),
            prefix: number("id"),
        },
        "getmouseposition" => Command::GetMousePosition,
        "setdebuglevel" => Command::SetDebugLevel,
        "registercheatevent" => Command::RegisterCheat(lower("cheat"), number("value")),
        "setmouseasreturn" => Command::SetMouseAsReturn {
            is_valid: is_one_of(&["left", "right", "both", "none"]),
        },
        "setmousewheelaskeys" => Command::SetMouseWheelAsKeys {
            is_valid: is_one_of(&["updown", "leftright", "none"]),
        },
        _ => {
            output::debug(format_args!("Ineluki: Unknown command {action}"));
            return None;
        }
    })
}

/// `ExecuteScriptList` of `autorun.script`: a file with the path of a script in each line
pub fn autorun(game: &mut Game) {
    let folder = game.files.folder();
    let Some(list) = folder.find("autorun.script", &[]) else {
        return;
    };
    let file = folder.open_exact(&list).and_then(|file| file.into_bytes());
    let Ok(bytes) = file else {
        return;
    };
    output::debug(format_args!("Ineluki: Processing script list {list}"));
    // Nothing is loaded any more
    if game.exit_flag {
        return;
    }

    let mut rest = bytes.as_slice();
    let lines = std::iter::from_fn(|| read_line(&mut rest)).filter(|line| !line.is_empty());
    let lines: Vec<String> = lines
        .map(|line| String::from_utf8_lossy(line).replace('\\', "/"))
        .collect();
    // Sic: with the same file twice the original waits for one of them for ever, and none
    // of the scripts runs
    let mut sorted: Vec<&String> = lines.iter().collect();
    sorted.sort_unstable();
    if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
        return;
    }
    for line in &lines {
        // The original also runs scripts outside of the folder of the game
        if !path::leaves(line)
            && let Some(path) = game.files.folder().find(line, &[])
        {
            execute_file(game, &path);
        }
    }
}

/// `Update`, once per frame in every scene
pub fn update(game: &mut Game) {
    if game.ineluki.key_support {
        update_keys(game);
    }
}

fn update_keys(game: &mut Game) {
    let Game { ineluki, input, .. } = game;
    let mut output = Vec::new();
    for (keys, changed) in [
        (&ineluki.keys_down, &input.raw_triggered),
        (&ineluki.keys_up, &input.raw_released),
    ] {
        let events = keys.iter().filter(|(key, _)| changed.contains(*key));
        output.extend(events.map(|(_, value)| *value));
    }

    let pressed = &input.raw_pressed;
    let pressed_count = pressed.count();
    for cheat in &mut ineluki.cheats {
        let Some(key) = cheat.keys.get(cheat.index) else {
            continue;
        };
        if pressed.contains(*key) {
            cheat.index += 1;
            if cheat.index >= cheat.keys.len() {
                output.push(cheat.value);
                cheat.index = 0;
            }
        } else if cheat.index > 0 {
            // The key before can still be down
            let previous = usize::from(pressed.contains(cheat.keys[cheat.index - 1]));
            if pressed_count > previous {
                cheat.index = 0;
            }
        }
    }
    for value in output {
        ineluki.add_output(value);
    }
}

/// `GetMidiTicks`: the next answer of a script, or the ticks of the music.
pub fn midi_ticks(game: &mut Game) -> i32 {
    if !game.ineluki.gives_output {
        return system::bgm_ticks(game);
    }
    game.ineluki.output.pop().unwrap_or(-1)
}

impl Ineluki {
    /// `mask_kb`: with the support for keys some of them are no buttons of the game any more,
    /// while the scripts still see them. `None` if all stay as they are.
    pub fn without_masked(&self, keys: &KeySet) -> Option<KeySet> {
        self.key_support.then(|| {
            let mut keys = keys.clone();
            for key in [Key::W, Key::S, Key::A, Key::D] {
                keys.set(key, false);
            }
            keys
        })
    }

    fn add_output(&mut self, value: i32) {
        if self.output.len() >= MAX_OUTPUT {
            // Nobody asks for the oldest ones any more
            self.output.drain(..MAX_OUTPUT / 2);
        }
        self.output.push(value);
    }
}

#[cfg(test)]
mod tests;
