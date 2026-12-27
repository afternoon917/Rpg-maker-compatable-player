//! The Destiny patch: scripts in comments. `src/game_destiny.cpp`.
//!
//! The original only reads the settings of the patch and writes the scripts into its log. Its
//! interpreter stops before the first word.

use std::io::{Read, Seek, SeekFrom};

use super::game::{Game, InterpreterId};
use super::output;
use crate::lcf::EventCommand;

/// `DESTINY_DLL` and `EXE_NAME`
const LIBRARY: &str = "Destiny.dll";
const PROGRAM: &str = "RPG_RT.exe";

/// Where the settings are in the program: numbers of 32 bits, one byte apart from each other
const SETTINGS_AT: u64 = 0x30689;
const SETTINGS_COUNT: usize = 7;

/// `Game_Destiny`
#[derive(Default)]
pub struct Destiny {
    /// `None` without the library
    pub settings: Option<Settings>,
}

/// What `Initialize` gets from the program
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// How many texts and numbers the scripts can use. As nothing uses them, they are not made
    /// here: the original fails when there is not enough memory for them.
    pub strings: u32,
    pub floats: u32,
    pub dwords: u32,
    /// Bits for colors, events, Harmony and a protected mode, which nobody asks for
    pub extra: u32,
    /// The upper half is 0x2000 or 0x2003.
    pub game_version: u32,
    /// 0 is German, all others are English.
    pub language: u32,
    pub dll_version: u32,
}

impl Settings {
    /// Reads them from the bytes at [`SETTINGS_AT`]. Those that are missing are 0.
    fn read(bytes: &[u8; SETTINGS_COUNT * 5]) -> Self {
        let number = |index: usize| {
            let at = index * 5;
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        Self {
            strings: number(0),
            floats: number(1),
            dwords: number(2),
            extra: number(3),
            game_version: number(4),
            language: number(5),
            dll_version: number(6),
        }
    }
}

/// `Load`, at the start of the game
pub fn load(game: &mut Game) {
    let folder = game.files.folder();
    // Sic: only with the upper case letter, if the system knows a difference
    if folder.open_exact(LIBRARY).is_err() {
        return;
    }
    let mut bytes = [0; SETTINGS_COUNT * 5];
    if let Ok(mut program) = folder.open(PROGRAM, &[])
        && program.seek(SeekFrom::Start(SETTINGS_AT)).is_ok()
    {
        let mut at = 0;
        while let Ok(count @ 1..) = program.read(&mut bytes[at..]) {
            at += count;
        }
    }
    initialize(game, Settings::read(&bytes));
}

/// `Initialize`
fn initialize(game: &mut Game, settings: Settings) {
    let major = settings.game_version >> 16;
    if !matches!(major, 0x2000 | 0x2003) {
        game.error(format_args!("[Destiny]: {major} is not a valid version"));
        return;
    }
    let language = if settings.language == 0 {
        "Deutsch"
    } else {
        "English"
    };
    let version = settings.dll_version;
    output::debug(format_args!("[Destiny] Initialized"));
    output::debug(format_args!("[Destiny] Language: {language}"));
    output::debug(format_args!(
        "[Destiny] DLL Version: {}.{}",
        version >> 16,
        version & 0xffff
    ));
    output::debug(format_args!("[Destiny] Dwords: {}", settings.dwords));
    output::debug(format_args!("[Destiny] Floats: {}", settings.floats));
    output::debug(format_args!("[Destiny] Strings: {}", settings.strings));
    output::debug(format_args!(
        "[Destiny] RPG Maker version: {}",
        if major == 0x2003 { 2003 } else { 2000 }
    ));
    game.destiny.settings = Some(settings);
}

/// `Main`: the script begins at the command of the interpreter, which goes on behind it.
pub fn main(game: &mut Game, id: InterpreterId) -> bool {
    let interpreter = game.interpreter_mut(id);
    let Some(frame) = interpreter.frame_mut() else {
        return true;
    };
    // `MakeString`: the comment and all its lines
    let first = usize::try_from(frame.data.current_command).unwrap_or(0);
    let commands = frame.commands.iter().skip(first + 1);
    let lines = commands.take_while(|command| command.code == EventCommand::COMMENT_2);
    let mut script = (frame.commands.get(first)).map_or(String::new(), |line| line.string.clone());
    for line in lines {
        script.push('\n');
        script.push_str(&line.string);
        frame.data.current_command += 1;
    }
    frame.data.current_command += 1;
    output::debug(format_args!("DestinyScript Code:\n{script}"));
    true
}

#[cfg(test)]
mod tests {
    use super::super::testing::{self, Case, TestFolder};
    use super::*;
    use crate::engine::program::{self, Frame};
    use crate::lcf::EventPage;
    use crate::probe::play;

    #[test]
    fn the_settings_are_one_byte_apart() {
        let bytes: [u8; 35] = std::array::from_fn(|at| match at % 5 {
            // The upper half of a number and the byte between two of them
            2..5 => 0xff,
            _ => at as u8,
        });
        let settings = Settings::read(&bytes);
        assert_eq!(settings.strings, 0xffff_0100);
        assert_eq!(settings.floats, 0xffff_0605);
        assert_eq!(settings.dll_version, 0xffff_1f1e);
    }

    /// The scripts do nothing, but the lines after the first are skipped together with it.
    #[test]
    fn games_with_scripts() {
        let program = |game_version: u32, is_complete: bool| {
            let mut bytes = vec![0; SETTINGS_AT as usize];
            for number in [3, 0x64, 5, 1, game_version, 1, 0x2_0001] {
                bytes.extend(u32::to_le_bytes(number));
                bytes.push(0x55);
            }
            bytes.truncate(bytes.len() - if is_complete { 0 } else { 13 });
            bytes
        };
        let comment = |code, text| testing::text_command(code, 0, text, &[]);
        let commands = vec![
            comment(EventCommand::COMMENT, "$v[1] = 5;"),
            comment(EventCommand::COMMENT_2, "@raw 5"),
            comment(EventCommand::COMMENT_2, "$v[2] = 5;"),
            testing::set_variable(3, 7),
            comment(EventCommand::COMMENT, " $v[1] = 6;"),
            comment(EventCommand::COMMENT_2, "$v[2] = 6;"),
            comment(EventCommand::COMMENT, "$"),
            testing::wait(3),
            comment(EventCommand::COMMENT_2, "$v[2] = 7;"),
        ];
        let database = testing::database();
        let trigger = EventPage::TRIGGER_PARALLEL;
        let map = testing::map_with(vec![testing::event(1, 1, 1, trigger, commands)]);
        let settings = b"[Patch]\nDestiny=1".to_vec();
        for (name, library, program) in [
            (
                "destiny",
                LIBRARY,
                ("RPG_RT.exe", program(0x2000_0107, true)),
            ),
            (
                "destiny-2003",
                LIBRARY,
                ("rpg_rt.EXE", program(0x2003_0107, true)),
            ),
            ("destiny-none", "other.dll", ("RPG_RT.exe", Vec::new())),
        ] {
            let game = testing::compare_with_original(&Case {
                frames: 20,
                files: vec![
                    ("EasyRPG.ini", settings.clone()),
                    (library, Vec::new()),
                    program,
                ],
                ..Case::new(name, &database, vec![map.clone()])
            });
            assert_eq!(
                game.destiny.settings.is_some(),
                library == LIBRARY,
                "{name}"
            );
            assert_eq!(game.variables.get(3), 7);
        }

        // Here the version is cut off
        let folder = TestFolder::new("destiny-short");
        let case = Case {
            files: vec![
                ("EasyRPG.ini", settings),
                (LIBRARY, Vec::new()),
                ("RPG_RT.exe", program(0x2000_0107, false)),
            ],
            ..Case::new("destiny-short", &database, vec![map])
        };
        testing::write_game(&folder.0, &case);
        let path = folder.0.to_str().unwrap().to_owned();
        let mut game = play::load(&["--project-path".into(), path]).ok().unwrap();
        while let Frame::Done = program::next_frame(&mut game) {
            assert!(game.frames < 100);
        }
        let error = game.report.error.as_deref();
        assert_eq!(error, Some("[Destiny]: 0 is not a valid version"));
    }

    #[test]
    fn a_program_of_another_version_ends_the_game() {
        for (game_version, is_valid) in [(0x2000_0107, true), (0x2003_0000, true), (0x2002, false)]
        {
            let mut game = testing::game(Vec::new());
            let settings = Settings {
                game_version,
                ..Default::default()
            };
            initialize(&mut game, settings);
            assert_eq!(game.report.error.is_none(), is_valid, "{game_version:x}");
            assert_eq!(game.destiny.settings.is_some(), is_valid);
        }
    }
}
