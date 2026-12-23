//! Options of the command line: `src/cmdline_parser.cpp` and `Player::ParseCommandLine`.

use crate::engine::env::GameConfig;
use crate::engine::program::StartOptions;

#[derive(Clone, Debug, Default)]
pub struct CommandLine {
    pub start: StartOptions,
    /// Engine and patches, see [`super::config`]
    pub config: GameConfig,
    pub project_path: Option<String>,
    pub save_path: Option<String>,
    pub language_path: Option<String>,
    pub language: Option<String>,
    /// Empty without `--encoding`
    pub encoding: String,
    pub replay_input: Option<String>,
    /// `--seed`, `None` for one from the clock. Only numbers above 0 count
    pub seed: Option<i32>,
    pub rtp_path: Option<String>,
    pub no_rtp: bool,
    pub test_play: bool,
}

/// Unknown options are skipped, as in the original.
pub fn parse(args: &[String]) -> CommandLine {
    todo!("Setup")
}
