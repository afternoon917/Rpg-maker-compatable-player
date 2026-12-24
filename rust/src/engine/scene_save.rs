//! Where the game is saved: `src/scene_save.cpp`. The file itself is made in `save.rs`.

use super::game::Game;
use super::scene_file::SceneFile;
use super::scene_state::Scene;
use super::view::window::Window;
use super::{save, scene};

pub struct SceneSave {
    file: SceneFile,
}

impl SceneSave {
    pub fn start(game: &mut Game) -> Self {
        let message = game.env.db.terms.save_game_message.clone();
        let mut file = SceneFile::start(game, &message);
        for file in &mut file.files {
            file.is_enabled = true;
            file.refresh(game);
        }
        Self { file }
    }
}

impl Scene for SceneSave {
    fn update(&mut self, game: &mut Game) {
        self.file.update(game, |game, slot| {
            save::save(game, slot);
            scene::pop(game);
        });
    }

    fn window(&self, index: usize) -> Option<&Window> {
        self.file.window(index)
    }
}
