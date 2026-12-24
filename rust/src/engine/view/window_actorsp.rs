//! The SP of an actor in battles: `src/window_actorsp.cpp`.

use super::window::Window;
use crate::engine::game::Game;

pub struct WindowActorSp {
    pub window: Window,
}

impl WindowActorSp {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, _game: &Game) {
        self.window.clear_contents();
    }
}
