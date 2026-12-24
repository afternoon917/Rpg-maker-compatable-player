//! The places to which a skill can go: `src/window_teleport.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::lcf::SaveTarget;

pub struct WindowTeleport {
    pub window: Window,
    pub list: Selectable,
}

impl WindowTeleport {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let window = Window::new(game, x, y, width, height);
        let mut list = Selectable::new(0);
        list.column_max = 2;
        let mut this = Self { window, list };
        this.refresh(game);
        this
    }

    pub fn refresh(&mut self, game: &Game) {
        let targets = &game.targets.teleports;
        self.list.item_max = targets.len() as i32;
        self.list.create_contents(&mut self.window);
        for (index, target) in (0..).zip(targets) {
            let rect = self.list.item_rect(&self.window, index);
            let maps = &game.env.tree.maps;
            let map = maps.iter().find(|map| map.id == target.map_id);
            let name = map.map_or("", |map| &map.name);
            if let Some(contents) = &mut self.window.contents {
                contents.clear_rect(&rect);
            }
            let color = system_color::DEFAULT;
            let at = (rect.x, rect.y);
            (self.window).draw_text(game, at, color, name, Align::Left);
        }
    }

    /// `GetTarget`: the place under the cursor
    pub fn target<'a>(&self, game: &'a Game) -> Option<&'a SaveTarget> {
        game.targets
            .teleports
            .get(usize::try_from(self.list.index).ok()?)
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
