//! The scene `Language`: `src/scene_language.cpp` without the drawing.

use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::window_selectable::Selectable;

/// Languages that are visible at once
const PAGE_ROWS: i32 = 9;

#[derive(Debug, Default)]
pub struct SceneLanguage {
    /// The language of the game itself, then those of `env.languages`
    pub window: Option<Selectable>,
}

/// Whether the player is asked before the title (`PushTitleScene`): on the first start of a
/// game with translations.
pub fn is_wanted_at_start(game: &Game) -> bool {
    game.start.language.is_none() && !game.env.languages.is_empty() && !game.has_savegame
}

pub fn start(game: &mut Game) {
    let count = 1 + game.env.languages.len() as i32;
    game.scenes.language.window = Some(Selectable::new(count, count.min(PAGE_ROWS)));
}

pub fn update(game: &mut Game) {
    let Some(window) = &mut game.scenes.language.window else {
        return;
    };
    let moved = window.update(&game.input);
    let index = window.index;
    if moved {
        system::se_play_system(game, Sfx::Cursor);
    }
    if game.input.is_triggered(Button::Decision) {
        system::se_play_system(game, Sfx::Decision);
        if index != 0 {
            // M6 loads the texts and leaves the scene one frame later
            game.report.missing_scene = Some("Language: translations");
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
