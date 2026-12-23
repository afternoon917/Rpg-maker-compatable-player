//! Engine and patches of a game: `src/game_config_game.cpp`. The settings of the player
//! itself (`src/game_config.cpp`) come in M4; here they have their defaults.

use crate::engine::env::GameConfig;

/// `Game_ConfigGame::LoadFromArgs`
pub fn load_from_args(args: &[String]) -> GameConfig {
    todo!("Setup")
}

/// `Game_ConfigGame::LoadFromStream`: the section `Game` and others of `EasyRPG.ini`.
pub fn load_from_ini(config: &mut GameConfig, ini: &crate::text::Ini) {
    todo!("Setup")
}
