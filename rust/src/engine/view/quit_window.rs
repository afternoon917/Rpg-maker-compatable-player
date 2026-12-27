//! The window that counts down while RESET is held: `src/game_quit.cpp`.

use super::list::{Id, priority};
use super::window_help::WindowHelp;
use crate::engine::env::FPS;
use crate::engine::game::Game;

const WIDTH: i32 = 160;
const HEIGHT: i32 = 32;

/// `Game_Quit::Update` with its result, the time that is left. Without one RESET is not held.
/// The window stays then, but nobody sees it. It has the text of the last time, so that text
/// keeps its colors if the system graphic changes, as in the original.
pub fn update(game: &mut Game, time_left: Option<f64>) {
    let Some(time_left) = time_left else {
        if let Some(help) = &mut game.view.quit_window {
            help.window.visible = false;
        }
        return;
    };
    let mut help = game.view.quit_window.take().unwrap_or_else(|| {
        let mut help = WindowHelp::new(game, 0, 0, WIDTH, HEIGHT);
        help.window.back_opacity = 128;
        help.window.z = priority::OVERLAY - 20;
        game.view.list.add(Id::QuitWindow);
        help
    });
    help.window.visible = true;
    help.window.x = game.env.screen_width / 2 - WIDTH / 2;
    help.window.y = game.env.screen_height / 2 - HEIGHT / 2;
    let seconds = (time_left + f64::from(FPS - 1)) as i32 / FPS;
    help.set_text(game, &format!("Restarting in {seconds} sec ..."));
    help.window.update(game);
    game.view.quit_window = Some(help);
}
