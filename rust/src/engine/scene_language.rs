//! The scene `Language`: `src/scene_language.cpp`.

use std::iter;

use super::game::Game;
use super::input::Button;
use super::missing_scene;
use super::scene::{self, SceneKind};
use super::scene_title;
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::list::Id;
use super::view::title;
use super::view::window_command::WindowCommand;
use super::view::window_help::WindowHelp;

/// Languages that are visible at once
const PAGE_ROWS: usize = 9;

#[derive(Default)]
pub struct SceneLanguage {
    pub window: Option<LanguageWindow>,
}

pub struct LanguageWindow {
    /// The language of the game itself, then those of `env.languages`
    pub command: WindowCommand,
    /// Has a line about the language under the cursor
    pub help: WindowHelp,
}

/// Whether the player is asked before the title (`PushTitleScene`): on the first start of a
/// game with translations.
pub fn is_wanted_at_start(game: &Game) -> bool {
    game.start.language.is_none() && !game.env.languages.is_empty() && !game.has_savegame
}

pub fn start(game: &mut Game) {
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
    set_help(game, &command, &mut help);
    game.scenes.language.window = Some(LanguageWindow { command, help });
    game.view.list.add(Id::LanguageWindow);
    game.view.list.add(Id::HelpWindow);
}

/// The text about the language under the cursor
fn set_help(game: &Game, command: &WindowCommand, help: &mut WindowHelp) {
    let language = match command.list.help_index {
        0 => Some(&game.env.default_language),
        index => game.env.languages.get((index - 1) as usize),
    };
    let text = language.map_or("", |language| &language.description);
    help.set_text(game, text);
}

pub fn update(game: &mut Game) {
    let Some(mut window) = game.scenes.language.window.take() else {
        return;
    };
    let moved = window.command.update(game);
    let index = window.command.list.index;
    set_help(game, &window.command, &mut window.help);
    window.help.window.update(game);
    game.scenes.language.window = Some(window);
    if moved {
        system::se_play_system(game, Sfx::Cursor);
    }
    if game.input.is_triggered(Button::Decision) {
        system::se_play_system(game, Sfx::Decision);
        if index != 0 {
            // M6 loads the texts and leaves the scene one frame later
            missing_scene::report(game, "Language: translations");
        }
        if game.scenes.contains(SceneKind::Title) {
            scene::pop(game);
        } else {
            scene::replace(game, SceneKind::Title);
        }
    } else if game.input.is_triggered(Button::Cancel) {
        system::se_play_system(game, Sfx::Cancel);
        if !game.scenes.contains(SceneKind::Title) {
            transition::init_erase(game, Type::FadeOut, None);
        }
        scene::pop(game);
    }
}
