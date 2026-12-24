//! How many of an item the party has: `src/window_shopstatus.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::party;
use crate::engine::text_draw::Align;

pub struct WindowShopStatus {
    pub window: Window,
    /// 0 for none
    item_id: i32,
}

impl WindowShopStatus {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self { window, item_id: 0 };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let (mut number, mut equipped) = (0, 0);
        if self.item_id != 0 {
            number = game.party.item_count(self.item_id);
            equipped = party::equipped_item_count(game, self.item_id);
        }
        let terms = &game.env.db.terms;
        let lines = [
            (2, &terms.possessed_items, number),
            (18, &terms.equipped_items, equipped),
        ];
        for (y, name, count) in lines {
            self.window.draw_text(game, (0, y), 1, name, Align::Left);
            let color = system_color::DEFAULT;
            let count = count.to_string();
            (self.window).draw_text(game, (120, y), color, &count, Align::Right);
        }
    }

    pub fn set_item_id(&mut self, game: &Game, item_id: i32) {
        if item_id != self.item_id {
            self.item_id = item_id;
            self.refresh(game);
        }
    }
}
