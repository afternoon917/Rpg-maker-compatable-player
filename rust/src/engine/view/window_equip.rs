//! What an actor wears: `src/window_equip.cpp`.

use super::window::Window;
use super::window_help::WindowHelp;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::lcf;

/// Where the names of the items begin, behind the names of the slots
const NAME_X: i32 = 60;

pub struct WindowEquip {
    pub window: Window,
    pub list: Selectable,
    actor_id: i32,
    /// The item of each slot, 0 for none
    data: [i32; 5],
}

impl WindowEquip {
    /// The first slot is selected, but the cursor is only there after `set_index` or an update.
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, actor_id: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut list = Selectable::new(0);
        list.index = 0;
        let mut this = Self {
            window,
            list,
            actor_id,
            data: [0; 5],
        };
        this.refresh(game);
        this
    }

    /// `GetItemId`: of the slot under the cursor
    pub fn item_id(&self) -> i32 {
        let index = usize::try_from(self.list.index).ok();
        index
            .and_then(|index| self.data.get(index))
            .copied()
            .unwrap_or(0)
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let Some(actor) = game.actors.get(self.actor_id) else {
            return;
        };
        let env = &game.env;
        self.data =
            [1, 2, 3, 4, 5].map(|slot| actor.equipment(env, slot).map_or(0, |item| item.id));
        self.list.item_max = self.data.len() as i32;
        for (slot, item_id) in (0..).zip(self.data) {
            let y = 16 * slot + 2;
            self.window.draw_equipment_type(game, actor, (0, y), slot);
            if let Some(item) = lcf::element(&env.db.items, item_id) {
                let color = system_color::DEFAULT;
                (self.window).draw_text(game, (NAME_X, y), color, &item.name, Align::Left);
            }
        }
    }

    /// `UpdateHelp`: to be called after everything that moves the cursor.
    pub fn update_help(&mut self, game: &Game, help: &mut WindowHelp) {
        if self.list.take_help().is_some() {
            let item = lcf::element(&game.env.db.items, self.item_id());
            help.set_text(game, item.map_or("", |item| &item.description));
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
