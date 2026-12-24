//! The face of an actor: `src/window_face.cpp`.

use super::window::Window;
use crate::engine::game::Game;

pub struct WindowFace {
    pub window: Window,
    actor_id: i32,
}

impl WindowFace {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window, actor_id };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        if let Some(actor) = game.actors.get(self.actor_id) {
            self.window.draw_actor_face(game, actor, (0, 0));
        }
    }
}
