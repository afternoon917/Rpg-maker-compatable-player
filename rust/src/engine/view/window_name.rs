//! The name that the player enters: `src/window_name.cpp`.

use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::{self, Align};
use crate::gfx::rect::Rect;

/// Pixels that a name can take: six wide or twelve narrow characters
const MAX_WIDTH: i32 = 12 * 6;

pub struct WindowName {
    pub window: Window,
    pub name: String,
}

impl WindowName {
    /// The name can be wider than what the player can enter.
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, name: &str) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self {
            window,
            name: String::new(),
        };
        this.set(game, name);
        this
    }

    pub fn set(&mut self, game: &Game, name: &str) {
        name.clone_into(&mut self.name);
        self.refresh(game);
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let color = system_color::DEFAULT;
        (self.window).draw_text(game, (2, 2), color, &self.name, Align::Left);
    }

    fn name_width(&self, game: &Game) -> i32 {
        let font = Font::current(&game.env, &game.system.data);
        text_draw::size(&font, &self.name).width
    }

    pub fn append(&mut self, game: &mut Game, text: &str) {
        let length = self.name.len();
        self.name.push_str(text);
        if self.name_width(game) <= MAX_WIDTH {
            self.refresh(game);
        } else {
            system::se_play_system(game, Sfx::Buzzer);
            self.name.truncate(length);
        }
    }

    /// The last character goes.
    pub fn erase(&mut self, game: &Game) {
        if self.name.pop().is_some() {
            self.refresh(game);
        }
    }

    /// Puts the cursor behind the name. The original does not call the update of its base
    /// class: the cursor does not blink and the system graphic stays.
    pub fn update(&mut self, game: &Game) {
        let width = self.name_width(game);
        self.window.cursor_rect = Rect::new(width + 2, 0, 16, 16);
    }
}
