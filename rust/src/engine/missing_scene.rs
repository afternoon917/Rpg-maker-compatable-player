//! Scenes that later stages port. The headless program ends when it comes to one. An app goes
//! on with `StartOptions::skip_missing_scenes`: as if the player had left the scene at once.

use super::game::Game;
use super::output;
use super::pictures;
use super::scene::{self, SceneKind};

/// A part that does not exist was needed in another way than as a scene.
pub fn report(game: &mut Game, name: &'static str) {
    if game.start.skip_missing_scenes {
        output::warning(format_args!("Not there yet: {name}"));
    } else {
        game.report.missing_scene.get_or_insert(name);
    }
}

/// Tells the player what is missing. A line on the screen has about 50 characters.
pub fn start(kind: SceneKind) {
    let text = match kind {
        SceneKind::Menu => "The menu is not there yet.",
        SceneKind::Save => "Saving is not there yet.",
        SceneKind::Load => "Loading a saved game is not there yet.",
        SceneKind::Battle => "Battles are not there yet. You have won.",
        SceneKind::Shop => "Shops are not there yet.",
        SceneKind::Name => "A name can not be changed yet.",
        SceneKind::Gameover => "Game over. Its picture is not there yet.",
        SceneKind::Settings => "The settings are not there yet.",
        SceneKind::Debug => "The debug menu is not there yet.",
        _ => "This menu is not there yet.",
    };
    output::warning(format_args!("{text}"));
}

/// Leaves the scene.
pub fn update(game: &mut Game, kind: SceneKind) {
    match kind {
        SceneKind::Battle => {
            // `Scene_Battle::EndBattle` and `Game_Battle::Quit` after a victory
            game.party.data.battles += 1;
            game.party.data.victories += 1;
            pictures::on_battle_end(game);
            if game.start.battle_test.is_some() {
                scene::pop_until(game, SceneKind::Null);
            } else {
                scene::pop(game);
            }
        }
        SceneKind::Gameover if scene::return_to_title(game) => {}
        _ => scene::pop(game),
    }
}
