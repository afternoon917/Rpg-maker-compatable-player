//! The window with the money: `src/window_gold.cpp`.

use super::window::Window;
use crate::engine::game::Game;

pub struct WindowGold {
    pub window: Window,
}

impl WindowGold {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut gold = Self { window };
        gold.refresh(game);
        gold
    }

    /// Writes the money of the party into the window.
    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let (width, _) = self.window.contents_size();
        let money = game.party.data.gold;
        self.window.draw_currency(game, (width, 2), money);
    }
}
