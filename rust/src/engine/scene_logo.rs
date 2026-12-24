//! The scene `Logo`: `src/scene_logo.cpp`.

use super::game::Game;
use super::input::Button;
use super::player_settings::StartupLogos;
use super::scene::{self, SceneRequest};
use super::view::logo;
use super::{load, output, program};
use crate::files::savegame_name;

#[derive(Debug, Default)]
pub struct SceneLogo {
    /// 0 is the logo of EasyRPG, then come `Scenes::extra_logos` of the game.
    pub index: usize,
    pub frame_counter: i32,
    /// Width and height of the screen for `create_game_objects`
    pub game_size: Option<(i32, i32)>,
}

pub fn start(game: &mut Game) {
    if !is_skipped(game) {
        // The first logo has two pictures
        let is_second = game.scenes.logo.index == 0 && game.rand.chance_of(1, 32);
        logo::create(game, is_second);
        logo::draw_text(game, false);
    }
}

fn is_skipped(game: &Game) -> bool {
    game.env.debug_flag || game.start.battle_test.is_some()
}

pub fn update(game: &mut Game) {
    // The original loads the game in the first update (`DetectGame`)
    if game.scenes.logo.index == 0 && game.scenes.logo.frame_counter == 0 {
        program::create_game_objects(game);
    }
    let logo = &mut game.scenes.logo;
    logo.frame_counter += 1;
    if game.input.is_pressed(Button::Shift) {
        logo.frame_counter -= 1;
        logo::draw_text(game, true);
    }
    let logo = &game.scenes.logo;
    let (index, frames) = (logo.index, if logo.index == 0 { 60 } else { 90 });
    let is_over = logo.frame_counter == frames;

    if index > 0 && game.input.is_triggered(Button::SettingsMenu) {
        scene::push(game, SceneRequest::Settings);
    }
    let skips = is_skipped(game);
    if !(skips
        || is_over
        || game.input.is_triggered(Button::Decision)
        || game.input.is_triggered(Button::Cancel))
    {
        return;
    }
    // The original does not even load the logos of the game without them
    let shows_more = game.player_settings.startup_logos != StartupLogos::None;
    if !skips && shows_more && index < game.scenes.extra_logos.len() {
        scene::replace(game, SceneRequest::Logo);
        game.scenes.logo.index = index + 1;
        return;
    }
    scene::replace_with_title(game);
    if game.start.load_game_id > 0 {
        let id = game.start.load_game_id;
        let name = savegame_name(id);
        output::debug(format_args!("Loading Save {name}"));
        // The error is for a file without a name if there is none
        let name = game.files.save.find(&name).unwrap_or_default();
        load::load_savegame(game, &name, id);
    }
}
