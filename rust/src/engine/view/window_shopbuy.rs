//! What is for sale in a shop: `src/window_shopbuy.cpp`.

use super::window::Window;
use super::window_base::item_color;
use super::window_help::WindowHelp;
use crate::engine::game::Game;
use crate::engine::party::Party;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::lcf;

pub struct WindowShopBuy {
    pub window: Window,
    pub list: Selectable,
    /// IDs of the items, all of them in the database
    goods: Vec<i32>,
}

impl WindowShopBuy {
    /// Without contents until the first [`refresh`](Self::refresh)
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, goods: Vec<i32>) -> Self {
        let window = Window::new(game, x, y, width, height);
        let mut list = Selectable::new(goods.len() as i32);
        list.index = 0;
        Self {
            window,
            list,
            goods,
        }
    }

    /// `GetItemId`: 0 in an empty shop
    pub fn item_id(&self) -> i32 {
        self.item_at(self.list.index)
    }

    fn item_at(&self, index: i32) -> i32 {
        let index = usize::try_from(index).ok();
        index
            .and_then(|index| self.goods.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// `CheckEnable`: there is money and room for one more.
    pub fn is_enabled(game: &Game, item_id: i32) -> bool {
        lcf::element(&game.env.db.items, item_id).is_some_and(|item| {
            item.price <= game.party.data.gold
                && game.party.item_count(item_id) < Party::max_item_count(&game.env, item_id)
        })
    }

    pub fn refresh(&mut self, game: &Game) {
        self.list.create_contents(&mut self.window);
        for (index, &item_id) in (0..).zip(&self.goods) {
            let Some(item) = lcf::element(&game.env.db.items, item_id) else {
                continue;
            };
            let rect = self.list.item_rect(&self.window, index);
            // What a font that is higher than a row drew into this one goes away
            if let Some(contents) = &mut self.window.contents {
                contents.clear_rect(&rect);
            }
            let color = item_color(Self::is_enabled(game, item_id));
            let at = (rect.x, rect.y);
            (self.window).draw_text(game, at, color, &item.name, Align::Left);
            let at = (rect.width, rect.y);
            let price = item.price.to_string();
            (self.window).draw_text(game, at, color, &price, Align::Right);
        }
    }

    /// `UpdateHelp`: to be called after everything that moves the cursor.
    pub fn update_help(&mut self, game: &Game, help: &mut WindowHelp) {
        // Not the cursor: it may have moved on since the help was wanted
        if let Some(index) = self.list.take_help() {
            let item = lcf::element(&game.env.db.items, self.item_at(index));
            help.set_text(game, item.map_or("", |item| &item.description));
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
