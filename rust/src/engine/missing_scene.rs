//! Scenes that later stages port, such as the debug menu. The headless program ends when it comes
//! to one. An app goes on with `StartOptions::skip_missing_scenes`: as if the player had left the
//! scene at once.

use super::game::Game;
use super::output;
use super::scene::SceneKind;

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
        SceneKind::Debug => "The debug menu is not there yet.",
        _ => "This scene is not there yet.",
    };
    output::warning(format_args!("{text}"));
}
