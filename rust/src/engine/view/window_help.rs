//! A window with one line of text: `src/window_help.cpp`. M4 adds other colors and alignments,
//! M6 the scrolling of long texts, which only lists of the player itself use.

use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};

pub struct WindowHelp {
    pub window: Window,
    text: String,
}

impl WindowHelp {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        Self {
            window,
            text: String::new(),
        }
    }

    /// Draws the text if it is another one. Spaces have half of their width, except in fonts
    /// where they are narrow already.
    pub fn set_text(&mut self, game: &Game, text: &str) {
        if self.text == text {
            return;
        }
        text.clone_into(&mut self.text);
        self.window.clear_contents();
        let font = Font::current(&game.env, &game.system.data);
        let space = match text_draw::size(&font, " ").width {
            width @ 6.. => width / 2,
            width => width,
        };
        let mut x = 0;
        for word in text.split(' ') {
            let color = system_color::DEFAULT;
            x += (self.window).draw_text(game, (x, 2), color, word, Align::Left) + space;
        }
    }
}
