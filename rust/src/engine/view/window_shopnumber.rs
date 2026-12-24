//! How many of an item are bought or sold: `src/window_shopnumber.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::Align;
use crate::gfx::rect::Rect;
use crate::lcf;

pub struct WindowShopNumber {
    pub window: Window,
    item_id: i32,
    item_max: i32,
    price: i32,
    pub number: i32,
}

impl WindowShopNumber {
    /// Empty until the first [`set_data`](Self::set_data) and refresh
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        Self {
            window,
            item_id: 0,
            item_max: 1,
            price: 0,
            number: 1,
        }
    }

    pub fn set_data(&mut self, item_id: i32, item_max: i32, price: i32) {
        self.item_id = item_id;
        self.item_max = item_max;
        self.price = price;
        self.number = 1;
    }

    /// `GetTotal`
    pub fn total(&self) -> i32 {
        self.price.wrapping_mul(self.number)
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let y = 34;
        let color = system_color::DEFAULT;
        if let Some(item) = lcf::element(&game.env.db.items, self.item_id) {
            (self.window).draw_text(game, (0, y), color, &item.name, Align::Left);
        }
        (self.window).draw_text(game, (132, y), color, "x", Align::Left);
        let number = self.number.to_string();
        (self.window).draw_text(game, (132 + 30, y), color, &number, Align::Right);
        let (x, width) = if self.item_max >= 100 {
            (132 + 8, 26)
        } else {
            (132 + 14, 20)
        };
        self.window.cursor_rect = Rect::new(x, y - 2, width, 16);
        let right = self.window.contents_size().0;
        (self.window).draw_currency(game, (right, y + 32), self.total());
    }

    pub fn update(&mut self, game: &mut Game) {
        self.window.update(game);
        if !self.window.active {
            return;
        }
        let input = &game.input;
        let last = self.number;
        if input.is_repeated(Button::Right) && self.number < self.item_max {
            self.number += 1;
        } else if input.is_repeated(Button::Left) && self.number > 1 {
            self.number -= 1;
        } else if (input.is_repeated(Button::Up) || input.is_triggered(Button::ScrollUp))
            && self.number < self.item_max
        {
            self.number = self.number.saturating_add(10).min(self.item_max);
        } else if (input.is_repeated(Button::Down) || input.is_triggered(Button::ScrollDown))
            && self.number > 1
        {
            self.number = (self.number - 10).max(1);
        }
        if last != self.number {
            system::se_play_system(game, Sfx::Cursor);
            self.refresh(game);
        }
    }
}
