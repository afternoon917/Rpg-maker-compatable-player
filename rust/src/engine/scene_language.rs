//! The scene `Language`: `src/scene_language.cpp`.

use std::iter;

use super::game::Game;
use super::input::Button;
use super::missing_scene;
use super::player_settings::LanguageAtStart;
use super::scene::{self, SceneKind, SceneRequest};
use super::scene_state::Scene;
use super::scene_title;
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::title;
use super::view::window::Window;
use super::view::window_command::WindowCommand;
use super::view::window_help::WindowHelp;

/// Languages that are visible at once
const PAGE_ROWS: usize = 9;

pub struct SceneLanguage {
    /// The language of the game itself, then those of `env.languages`
    command: WindowCommand,
    /// Has a line about the language under the cursor
    help: WindowHelp,
}

/// Whether the player is asked before the title (`PushTitleScene`): for a game with
/// translations, always or on its first start as the settings say.
pub fn is_wanted_at_start(game: &Game) -> bool {
    let is_wanted = match game.player_settings.language_at_start {
        LanguageAtStart::Never => false,
        LanguageAtStart::FirstStart => !game.files.save.has_savegame(),
        LanguageAtStart::Always => true,
    };
    game.start.language.is_none() && !game.env.languages.is_empty() && is_wanted
}

impl SceneLanguage {
    pub fn start(game: &mut Game) -> Self {
        // Without a picture the background has the color of the system graphic
        if !game.env.db.system.title_name.is_empty() {
            title::create(game);
        }
        let languages = iter::once(&game.env.default_language).chain(&game.env.languages);
        let names: Vec<_> = languages.map(|language| language.name.clone()).collect();
        let rows = names.len().min(PAGE_ROWS);
        let mut command = WindowCommand::new(game, names, None, Some(rows));
        let mut help = WindowHelp::new(game, 0, 0, game.env.screen_width, 32);
        scene_title::place_window(game, &mut command.window);
        scene_title::set_transparency(game, &mut command.window);
        scene_title::set_transparency(game, &mut help.window);
        command.list.request_help(&command.window);
        let mut scene = Self { command, help };
        scene.update_help(game);
        scene
    }

    /// The text about the language under the cursor
    fn update_help(&mut self, game: &Game) {
        let language = match self.command.list.take_help() {
            None => return,
            Some(0) => Some(&game.env.default_language),
            Some(index) => game.env.languages.get((index - 1) as usize),
        };
        let text = language.map_or("", |language| &language.description);
        self.help.set_text(game, text);
    }
}

impl Scene for SceneLanguage {
    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.command.window, &self.help.window];
        windows.get(index).copied()
    }

    fn update(&mut self, game: &mut Game) {
        self.command.update(game);
        self.update_help(game);
        self.help.update(game);
        if game.input.is_triggered(Button::Decision) {
            system::se_play_system(game, Sfx::Decision);
            if self.command.list.index != 0 {
                // M6 loads the texts and leaves the scene one frame later
                missing_scene::report(game, "Language: translations");
            }
            if game.scenes.contains(SceneKind::Title) {
                scene::pop(game);
            } else {
                scene::replace(game, SceneRequest::Title);
            }
        } else if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            if !game.scenes.contains(SceneKind::Title) {
                transition::init_erase(game, Type::FadeOut, None);
            }
            scene::pop(game);
        }
    }
}
