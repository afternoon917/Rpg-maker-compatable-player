//! The items that an actor can wear in a slot: `src/window_equipitem.cpp`.

use super::window_item::{Filter, WindowItem};
use crate::engine::game::Game;
use crate::lcf::{self, Item};

pub struct WindowEquipItem {
    pub items: WindowItem,
    actor_id: i32,
    /// `Item::Type` of what fits into the slot
    item_type: i32,
}

impl WindowEquipItem {
    /// For the slot 0 (weapon) to 4 (accessory). Empty until the first refresh.
    pub fn new(
        game: &Game,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        actor_id: i32,
        slot: i32,
    ) -> Self {
        let has_two_weapons =
            (game.actors.get(actor_id)).is_some_and(|actor| actor.has_two_weapons());
        let item_type = match slot {
            0 => Item::TYPE_WEAPON,
            1 if has_two_weapons => Item::TYPE_WEAPON,
            1 => Item::TYPE_SHIELD,
            2 => Item::TYPE_ARMOR,
            3 => Item::TYPE_HELMET,
            _ => Item::TYPE_ACCESSORY,
        };
        Self {
            items: WindowItem::new(game, x, y, width, height),
            actor_id,
            item_type,
        }
    }

    pub fn refresh(&mut self, game: &Game) {
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        let item_type = self.item_type;
        // `CheckInclude`: nothing at all for fixed equipment, else the empty place too
        let includes = |item_id: i32, _is_empty: bool| {
            if actor.is_equipment_fixed(&game.env, false) {
                return false;
            }
            if item_id == 0 {
                return true;
            }
            let item = lcf::element(&game.env.db.items, item_id);
            item.is_some_and(|item| item.r#type == item_type)
                && game.party.item_count(item_id) != 0
                && actor.is_equippable(&game.env, item_id)
        };
        let enables = |_| true;
        self.items.refresh_with(game, Filter { includes, enables });
    }
}
