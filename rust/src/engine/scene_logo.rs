//! The scene `Logo`: `src/scene_logo.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene::{self, SceneKind};
use super::view::logo;
use super::{missing_scene, output, program};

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
        scene::push(game, SceneKind::Settings);
    }
    let skips = is_skipped(game);
    if !(skips
        || is_over
        || game.input.is_triggered(Button::Decision)
        || game.input.is_triggered(Button::Cancel))
    {
        return;
    }
    if !skips && index < game.scenes.extra_logos.len() {
        scene::replace(game, SceneKind::Logo);
        game.scenes.logo.index = index + 1;
        return;
    }
    scene::replace_with_title(game);
    if game.start.load_game_id > 0 {
        output::debug(format_args!("Loading Save {:02}", game.start.load_game_id));
        // M4: `Player::LoadSavegame`
        missing_scene::report(game, SceneKind::Load.name());
    }
}
