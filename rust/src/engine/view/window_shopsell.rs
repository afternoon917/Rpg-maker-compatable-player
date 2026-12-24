//! The items of the party in a shop: `src/window_shopsell.cpp`.

use super::window_item::WindowItem;
use crate::engine::game::Game;

pub struct WindowShopSell {
    pub items: WindowItem,
}

impl WindowShopSell {
    /// Empty until the first refresh
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            items: WindowItem::new(game, x, y, width, height),
        }
    }
}
