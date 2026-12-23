//! Everything that is decided before a game runs: command line, encoding, engine, patches.
//! `Player::CreateGameObjects` and `GetEncoding` of `src/player.cpp`.
//!
//! Nothing here knows the running game: it goes from a folder to a [`GameSetup`].

// Goes away with the last `todo!()`
#![allow(unused_variables, dead_code)]

pub mod command_line;
pub mod config;
pub mod exe_reader;

use crate::engine::env::Env;
use crate::files::{Extensions, GameFiles, View};
use crate::lcf::{Database, TreeMap};
use crate::text::Encoding;

use command_line::CommandLine;

/// A game that is ready to start.
pub struct GameSetup {
    /// With configuration, database, map tree, encoding, sizes and constants
    pub env: Env,
    pub files: GameFiles,
    /// The folder with the saved games has at least one
    pub has_savegame: bool,
    /// Logos of the game after the one of EasyRPG: `Logo/LOGO1` to `LOGO3` or, without that
    /// folder, those of `RPG_RT.exe`
    pub extra_logos: usize,
    /// `Player::game_title`
    pub title: String,
}

/// Reads the game in a folder. `Err` has the text of the `Output::Error` of the original.
pub fn load(folder: View, command_line: &CommandLine) -> Result<GameSetup, String> {
    todo!("Setup: CreateGameObjects")
}

/// `GetEncoding`: command line, then `RPG_RT.ini`, then detection with a trial of file names.
pub fn find_encoding(folder: &View, extensions: &Extensions, forced: &str) -> Encoding {
    todo!("Setup: GetEncoding")
}

/// `LoadDatabase`
pub fn load_database(
    folder: &View,
    extensions: &Extensions,
    encoding: Encoding,
) -> Result<(Database, TreeMap), String> {
    todo!("Setup: LoadDatabase")
}
