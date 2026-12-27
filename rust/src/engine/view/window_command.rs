//! A window with a list of commands: `src/window_command.cpp`.

use super::window::Window;
use super::window_base::item_color;
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::engine::window_selectable::Selectable;
use crate::gfx::rect::Rect;

pub struct WindowCommand {
    pub window: Window,
    pub list: Selectable,
    commands: Vec<String>,
    /// The others are gray.
    enabled: Vec<bool>,
}

impl WindowCommand {
    /// `width` is that of the longest command if it is `None`, and `rows` the number of
    /// commands.
    pub fn new(
        game: &Game,
        commands: Vec<String>,
        width: Option<i32>,
        rows: Option<usize>,
    ) -> Self {
        let font = Font::current(&game.env, &game.system.data);
        let resolved = |text| text_draw::resolve_symbols(game, text);
        let widths = commands
            .iter()
            .map(|text| text_draw::size(&font, &resolved(text)));
        let widest = || widths.map(|size| size.width).max().unwrap_or(0) + 16;
        let width = width.unwrap_or_else(widest);
        let rows = rows.unwrap_or(commands.len()) as i32;
        let mut command = Self {
            window: Window::new(game, 0, 0, width, rows * 16 + 16),
            list: Selectable::new(0),
            commands: Vec::new(),
            enabled: Vec::new(),
        };
        command.set_commands(game, commands);
        command
    }

    /// `ReplaceCommands`: the cursor goes to the first one.
    pub fn set_commands(&mut self, game: &Game, commands: Vec<String>) {
        self.enabled = vec![true; commands.len()];
        self.list.index = 0;
        self.list.item_max = commands.len() as i32;
        self.commands = commands;
        let height = self.list.item_max.max(1) * self.list.row_height;
        self.window.create_contents(self.window.width - 16, height);
        self.list.set_top_row(&mut self.window, 0);
        for index in 0..self.commands.len() {
            self.draw_item(game, index);
        }
    }

    fn draw_item(&mut self, game: &Game, index: usize) {
        let height = self.list.row_height;
        let y = height * index as i32;
        if let Some(contents) = &mut self.window.contents {
            let width = contents.width();
            contents.clear_rect(&Rect::new(0, y, width, height));
        }
        let color = item_color(self.enabled[index]);
        let text = &self.commands[index];
        let at = (0, y + height / 8);
        self.window.draw_text(game, at, color, text, Align::Left);
    }

    /// `SetItemEnabled`. A number without a command does nothing, also in the other functions.
    pub fn set_enabled(&mut self, game: &Game, index: usize, enabled: bool) {
        if let Some(old) = self.enabled.get_mut(index) {
            *old = enabled;
            self.draw_item(game, index);
        }
    }

    /// `IsItemEnabled`
    pub fn is_enabled(&self, index: usize) -> bool {
        self.enabled.get(index).copied().unwrap_or(false)
    }

    /// `SetItemText`
    pub fn set_text(&mut self, game: &Game, index: usize, text: String) {
        if let Some(old) = self.commands.get_mut(index) {
            *old = text;
            self.draw_item(game, index);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}
