//! A window with one line of text: `src/window_help.cpp`.

use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};

pub struct WindowHelp {
    pub window: Window,
    text: String,
    color: i32,
    align: Align,
    /// Where the next text begins
    text_x: i32,
    /// Pixels of the whole text
    text_width: i32,
    scroll: i32,
    /// For [`Animation::BackAndForth`]
    scrolls_right: bool,
    animation: Animation,
}

/// How a text moves that is wider than the window
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Animation {
    #[default]
    None,
    /// To the end and back
    BackAndForth,
    /// Always to the left, and then from the start again
    Loop,
}

/// Pixels between the end of a text and its next start
const LOOP_GAP: i32 = 18;

impl WindowHelp {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        Self {
            window,
            text: String::new(),
            color: system_color::DEFAULT,
            align: Align::Left,
            text_x: 0,
            text_width: 0,
            scroll: 0,
            scrolls_right: false,
            animation: Animation::None,
        }
    }

    /// Draws the text if it is another one.
    pub fn set_text(&mut self, game: &Game, text: &str) {
        self.set_text_with(game, text, system_color::DEFAULT, Align::Left, true);
    }

    /// The same with a color of the system graphic. Spaces have half of their width with
    /// `half_spaces`, except in fonts where they are narrow already.
    pub fn set_text_with(
        &mut self,
        game: &Game,
        text: &str,
        color: i32,
        align: Align,
        half_spaces: bool,
    ) {
        if self.text == text && (self.color, self.align) == (color, align) {
            return;
        }
        self.window.clear_contents();
        self.text_x = 0;
        self.add_text(game, text, color, align, half_spaces);
        text.clone_into(&mut self.text);
        (self.color, self.align) = (color, align);
        self.scroll = 0;
        self.scrolls_right = false;
        self.text_width = self.text_x;
    }

    pub fn clear(&mut self) {
        self.window.clear_contents();
        self.text.clear();
        (self.color, self.align) = (system_color::DEFAULT, Align::Left);
        self.text_x = 0;
    }

    /// Draws a text behind the one that is there.
    pub fn add_text(
        &mut self,
        game: &Game,
        text: &str,
        color: i32,
        align: Align,
        half_spaces: bool,
    ) {
        let font = Font::current(&game.env, &game.system.data);
        let space = match text_draw::size(&font, " ").width {
            width @ 6.. if half_spaces => width / 2,
            width => width,
        };
        for (index, word) in text.split(' ').enumerate() {
            if index > 0 {
                self.text_x += space;
            }
            self.text_x += (self.window).draw_text(game, (self.text_x, 2), color, word, align);
        }
    }

    pub fn set_animation(&mut self, animation: Animation) {
        self.scroll = 0;
        self.animation = animation;
    }

    pub fn update(&mut self, game: &Game) {
        self.window.update(game);
        self.update_scroll(game);
    }

    fn update_scroll(&mut self, game: &Game) {
        let (width, _) = self.window.contents_size();
        if self.text_width <= width {
            return;
        }
        let starts = match self.animation {
            Animation::None => return,
            Animation::BackAndForth => {
                self.scroll += if self.scrolls_right { 1 } else { -1 };
                let end = if self.scrolls_right {
                    0
                } else {
                    width - self.text_width
                };
                if self.scroll == end {
                    self.scrolls_right = !self.scrolls_right;
                }
                1
            }
            Animation::Loop => {
                self.scroll -= 1;
                if self.scroll == -self.text_width - LOOP_GAP {
                    self.scroll = 0;
                }
                2
            }
        };
        self.window.clear_contents();
        self.text_x = self.scroll;
        let text = std::mem::take(&mut self.text);
        for start in 0..starts {
            if start > 0 {
                self.text_x += LOOP_GAP;
            }
            self.add_text(game, &text, self.color, self.align, true);
        }
        self.text = text;
    }
}
