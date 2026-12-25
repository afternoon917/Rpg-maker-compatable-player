//! The items of the party: `src/window_item.cpp`.

use super::window::Window;
use super::window_base::item_color;
use super::window_help::WindowHelp;
use crate::engine::game::Game;
use crate::engine::party;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::lcf::{self, Item, Terms};

/// Also the list in [`WindowEquipItem`](super::window_equipitem::WindowEquipItem) and
/// [`WindowShopSell`](super::window_shopsell::WindowShopSell), which show and enable other items.
pub struct WindowItem {
    pub window: Window,
    pub list: Selectable,
    /// IDs of the items. 0 is an empty place.
    data: Vec<i32>,
    /// IDs of what the actor of a battle wears and what can be used for its skill. It is in the
    /// list too, and each one counts.
    pub equipment: Vec<i32>,
}

/// Which items are in the list and which of them can be chosen
pub struct Filter<Includes, Enables> {
    /// `CheckInclude`. The second argument tells whether the list is still empty; the last call
    /// is for the empty place with ID 0.
    pub includes: Includes,
    /// `CheckEnable`
    pub enables: Enables,
}

impl WindowItem {
    /// Empty until the first refresh
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut list = Selectable::new(0);
        list.column_max = 2;
        Self {
            window: Window::new(game, x, y, width, height),
            list,
            data: Vec::new(),
            equipment: Vec::new(),
        }
    }

    /// `GetItem`: 0 for none
    pub fn item_id(&self) -> i32 {
        self.item_at(self.list.index)
    }

    fn item_at(&self, index: i32) -> i32 {
        let index = usize::try_from(index).ok();
        index
            .and_then(|index| self.data.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// `Refresh` of the list of items itself. The lists for equipment and selling have their
    /// own filters, see [`refresh_with`](Self::refresh_with).
    pub fn refresh(&mut self, game: &Game) {
        self.refresh_with(
            game,
            Filter {
                includes: |item_id, is_empty| item_id > 0 || (is_empty && item_id == 0),
                enables: |item_id| is_enabled(game, item_id),
            },
        );
    }

    /// `Refresh`
    pub fn refresh_with(
        &mut self,
        game: &Game,
        filter: Filter<impl Fn(i32, bool) -> bool, impl Fn(i32) -> bool>,
    ) {
        self.data.clear();
        for item_id in game.party.data.item_ids.iter().map(|id| i32::from(*id)) {
            if (filter.includes)(item_id, self.data.is_empty()) {
                self.data.push(item_id);
            }
        }
        for &item_id in &self.equipment {
            let item = lcf::element(&game.env.db.items, item_id);
            let index = self.data.partition_point(|id| *id < item_id);
            if item.is_some_and(|item| item.skill_id > 0) && self.data.get(index) != Some(&item_id)
            {
                self.data.insert(index, item_id);
            }
        }
        if (filter.includes)(0, self.data.is_empty()) {
            self.data.push(0);
        }
        self.list.item_max = self.data.len() as i32;
        self.list.create_contents(&mut self.window);
        self.list.set_index(&mut self.window, self.list.index);
        for index in 0..self.data.len() {
            self.draw_item(game, index, &filter.enables);
        }
    }

    fn draw_item(&mut self, game: &Game, index: usize, is_enabled: impl Fn(i32) -> bool) {
        let item_id = self.data[index];
        let rect = self.list.item_rect(&self.window, index as i32);
        // Also for the empty place: a long name on its left may reach into it
        if let Some(contents) = &mut self.window.contents {
            contents.clear_rect(&rect);
        }
        // An item that is not in the database can only come from a damaged saved game
        let Some(item) = lcf::element(&game.env.db.items, item_id) else {
            return;
        };
        let color = item_color(is_enabled(item_id));
        let at = (rect.x, rect.y);
        (self.window).draw_text(game, at, color, &item.name, Align::Left);
        let separator = &game.env.db.terms.easyrpg_item_number_separator;
        let separator = Terms::term_or_default(separator, ":");
        let worn = self.equipment.iter().filter(|id| **id == item_id).count() as i32;
        let number = game.party.item_count(item_id) + worn;
        let number = format!("{separator}{number:3}");
        let at = (rect.x + rect.width - 24, rect.y);
        (self.window).draw_text(game, at, color, &number, Align::Left);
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

/// `CheckEnable` of the list of items itself
pub fn is_enabled(game: &Game, item_id: i32) -> bool {
    let Some(item) = lcf::element(&game.env.db.items, item_id) else {
        return false;
    };
    // Medicine can always be chosen outside of a battle, also when it would do nothing
    let is_medicine = item.r#type == Item::TYPE_MEDICINE;
    (is_medicine && (!game.is_battle_running() || !item.occasion_field1))
        || party::is_item_usable(game, item_id, None)
}
