//! The keys of a button in the settings: `src/window_input_settings.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::keys::Key;
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;

/// `mapping_limit`: no more keys of a button are shown, and no more can be added.
pub const MAPPING_LIMIT: usize = 16;

pub struct WindowInputSettings {
    pub window: Window,
    pub list: Selectable,
    /// `None` until a button is chosen (`BUTTON_COUNT`)
    pub button: Option<Button>,
}

impl WindowInputSettings {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut list = Selectable::new(0);
        list.column_max = 2;
        Self {
            window,
            list,
            button: None,
        }
    }

    pub fn set_button(&mut self, game: &Game, button: Button) {
        self.button = Some(button);
        self.refresh(game);
    }

    fn keys<'a>(&self, game: &'a Game) -> impl Iterator<Item = Key> + 'a {
        let mapping = &game.player_settings.input.mapping;
        self.button
            .into_iter()
            .flat_map(|button| mapping.keys(button))
    }

    /// Removes the key under the cursor.
    pub fn remove_mapping(&mut self, game: &mut Game) {
        let index = usize::try_from(self.list.index).ok();
        let key = index.and_then(|index| self.keys(game).nth(index));
        if let Some((button, key)) = self.button.zip(key) {
            game.player_settings.input.mapping.remove(button, key);
            self.refresh(game);
        }
    }

    /// Gives the button the keys that it had at first.
    pub fn reset_mapping(&mut self, game: &mut Game) {
        if let Some(button) = self.button {
            let ui = game.player_settings.ui;
            game.player_settings.input.mapping.reset(button, ui);
            self.refresh(game);
        }
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let ui = game.player_settings.ui;
        let keys = self.keys(game).take(MAPPING_LIMIT);
        let names: Vec<_> = keys.map(|key| key.label(ui)).collect();
        // The cursor stays where it is, also behind the last key
        self.list.item_max = names.len() as i32;
        for (index, name) in (0..).zip(names) {
            let rect = self.list.item_rect(&self.window, index);
            // What a font that is higher than a row drew into this one goes away
            if let Some(contents) = &mut self.window.contents {
                contents.clear_rect(&rect);
            }
            let at = (rect.x, rect.y);
            (self.window).draw_text(game, at, system_color::DEFAULT, name, Align::Left);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
