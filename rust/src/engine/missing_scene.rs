//! Scenes that later stages port: battles and the debug menu. The headless program ends when it
//! comes to one. An app goes on with `StartOptions::skip_missing_scenes`: as if the player had
//! left the scene at once.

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
        SceneKind::Battle => "Battles are not there yet. You have won.",
        SceneKind::Debug => "The debug menu is not there yet.",
        _ => "This scene is not there yet.",
    };
    output::warning(format_args!("{text}"));
}

/// Leaves the scene.
pub fn update(game: &mut Game, kind: SceneKind) {
    if kind == SceneKind::Battle {
        // `Scene_Battle::EndBattle` and `Game_Battle::Quit` after a victory
        game.party.data.battles += 1;
        game.party.data.victories += 1;
        pictures::on_battle_end(game);
        if game.start.battle_test.is_some() {
            scene::pop_until(game, SceneKind::Null);
            return;
        }
    }
    scene::pop(game);
}
