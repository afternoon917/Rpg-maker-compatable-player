//! A window with commands beside each other: `src/window_command_horizontal.cpp`.

use super::window::Window;
use super::window_base::item_color;
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::engine::window_selectable::Selectable;

const HEIGHT: i32 = 32;

pub struct WindowCommandHorizontal {
    pub window: Window,
    pub list: Selectable,
    commands: Vec<String>,
    enabled: Vec<bool>,
}

impl WindowCommandHorizontal {
    /// Without a `width` there is room for all commands: each time a column is added, it is
    /// at least as wide as all before it together.
    pub fn new(game: &Game, commands: Vec<String>, width: Option<i32>) -> Self {
        let font = Font::current(&game.env, &game.system.data);
        let widths = commands
            .iter()
            .map(|text| text_draw::size(&font, text).width);
        let width = width.unwrap_or_else(|| widths.fold(0, |sum, width| sum + sum.max(width) + 16));
        let mut command = Self {
            window: Window::new(game, 0, 0, width, HEIGHT),
            list: Selectable::new(0),
            commands: Vec::new(),
            enabled: vec![true; commands.len()],
        };
        command.set_commands(game, commands);
        command
    }

    /// `ReplaceCommands`: the cursor goes to the first one. Which are gray stays, as in the
    /// original.
    pub fn set_commands(&mut self, game: &Game, commands: Vec<String>) {
        self.list.index = 0;
        self.list.item_max = commands.len() as i32;
        let height = self.list.item_max.max(1) * self.list.row_height;
        self.window.create_contents(self.window.width - 16, height);
        self.list.set_top_row(&mut self.window, 0);
        self.list.column_max = self.list.item_max.max(1);
        self.commands = commands;
        for index in 0..self.commands.len() {
            self.draw_item(game, index);
        }
    }

    fn draw_item(&mut self, game: &Game, index: usize) {
        let rect = self.list.item_rect(&self.window, index as i32);
        if let Some(contents) = &mut self.window.contents {
            contents.clear_rect(&rect);
        }
        let color = item_color(self.is_enabled(index));
        let text = &self.commands[index];
        (self.window).draw_text(game, (rect.x, rect.y), color, text, Align::Left);
    }

    /// `SetItemEnabled`. A number without a command does nothing.
    pub fn set_enabled(&mut self, game: &Game, index: usize, enabled: bool) {
        if let Some(old) = self.enabled.get_mut(index) {
            *old = enabled;
        }
        if index < self.commands.len() {
            self.draw_item(game, index);
        }
    }

    pub fn is_enabled(&self, index: usize) -> bool {
        self.enabled.get(index).copied().unwrap_or(false)
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
