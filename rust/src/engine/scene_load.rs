//! Which saved game goes on: `src/scene_load.cpp`.

use super::game::Game;
use super::load;
use super::scene_file::SceneFile;
use super::scene_state::Scene;
use super::view::window::Window;
use crate::files::savegame_name;

pub struct SceneLoad {
    file: SceneFile,
}

impl SceneLoad {
    pub fn start(game: &mut Game) -> Self {
        let message = game.env.db.terms.load_game_message.clone();
        Self {
            file: SceneFile::start(game, &message),
        }
    }
}

impl Scene for SceneLoad {
    fn update(&mut self, game: &mut Game) {
        self.file.update(game, |game, number| {
            // Empty if the file has gone meanwhile
            let name = game.files.save.find(&savegame_name(number));
            load::load_savegame(game, &name.unwrap_or_default(), number);
        });
    }

    fn window(&self, index: usize) -> Option<&Window> {
        self.file.window(index)
    }
}
