//! The text of one string variable in the debug menu, with switches for line breaks, commands
//! and JSON: `src/window_stringview.cpp`.

use super::window::Window;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::json::Json;
use crate::engine::pending_message::{Inserter, insert_values};
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::{self, Align};
use crate::engine::window_selectable::Selectable;
use crate::lcf::System;

const WIDTH: i32 = 288;
/// Characters in a row (`max_str_length`)
const ROW_LENGTH: i32 = 42;
/// The original makes an image for any number of lines, but it draws none that is higher than
/// 32767 pixels: with more lines than these the window is empty there and here.
const MAX_LINES: usize = 2048;

pub struct WindowStringView {
    pub window: Window,
    pub list: Selectable,
    auto_linebreak: bool,
    command_evaluation: bool,
    pretty_print: bool,
    text: String,
    /// The string had been read as JSON, which adds a third switch.
    is_json: bool,
    lines: Vec<String>,
    /// Numbers of the lines, 0 for those that go on. There can be more than lines.
    numbers: Vec<i32>,
    digits: i32,
}

impl WindowStringView {
    pub fn new(game: &Game, x: i32, y: i32) -> Self {
        Self {
            window: Window::new(game, x, y, WIDTH, 208),
            list: Selectable::new(1),
            auto_linebreak: false,
            command_evaluation: false,
            pretty_print: false,
            text: String::new(),
            is_json: false,
            lines: Vec::new(),
            numbers: Vec::new(),
            digits: 0,
        }
    }

    /// `SetDisplayData`
    pub fn set_text(&mut self, text: &str, is_json: bool) {
        self.text = text.to_owned();
        self.is_json = is_json;
    }

    /// `GetReservedLineCount`: the rows of the switches
    fn reserved(&self) -> i32 {
        if self.is_json { 3 } else { 2 }
    }

    /// `GetDisplayData`. A text that gets longer than [`Json::dump`] allows stays as it is.
    fn displayed(&self, game: &Game) -> String {
        let pretty = (self.is_json && self.pretty_print)
            .then(|| Json::parse(&self.text))
            .flatten()
            .and_then(|json| json.dump(Some(2)).ok());
        let text = pretty.unwrap_or_else(|| self.text.clone());
        if self.command_evaluation {
            insert_values(game, &text, Inserter::CommandCode)
        } else {
            text
        }
    }

    pub fn refresh(&mut self, game: &Game) {
        self.lines.clear();
        self.numbers.clear();
        let value = self.displayed(game);
        let line_count = value.split_terminator('\n').count();
        // The logarithm of 0 lines is used for no line
        self.digits = line_count.checked_ilog10().map_or(0, |log| log as i32 + 1);

        let limit = 6 * (ROW_LENGTH - self.digits);
        // `DefaultBitmapFont`: for a Japanese, Korean or Chinese game, or the narrow one
        let data = &game.system.data;
        let font_id = match data.graphics_name.is_empty() {
            true => game.env.db.system.font_id,
            false => data.font_id,
        };
        let mut font = Font::new(game.env.code_page(), font_id == System::FONT_MINCHO);
        font.has_numbered_symbols = game.env.is_patch_maniac();
        let has_end = value.ends_with('\n');
        for (number, line) in (1..).zip(value.split_terminator('\n').take(MAX_LINES)) {
            self.numbers.push(number);
            let is_last = number as usize == line_count && !has_end;
            if self.auto_linebreak && !is_last {
                let mut is_first = true;
                let (lines, numbers) = (&mut self.lines, &mut self.numbers);
                text_draw::word_wrap(&font, line, limit, |part| {
                    if !std::mem::take(&mut is_first) {
                        numbers.push(0);
                    }
                    if lines.len() < MAX_LINES {
                        lines.push(part.to_owned());
                    }
                });
            } else {
                self.lines.push(line.to_owned());
            }
        }
        self.lines.truncate(MAX_LINES);

        self.list.item_max = self.lines.len() as i32 + self.reserved();
        self.list.create_contents(&mut self.window);
        self.window.clear_contents();
        self.draw_switches(game);
        for index in 0..self.lines.len() {
            self.draw_line(game, index);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
        let index = self.list.index;
        if self.window.active
            && index >= 0
            && index < self.reserved()
            && game.input.is_triggered(Button::Decision)
        {
            let switch = match index {
                0 => &mut self.auto_linebreak,
                1 => &mut self.command_evaluation,
                _ => &mut self.pretty_print,
            };
            *switch = !*switch;
            system::se_play_system(game, Sfx::Decision);
            self.refresh(game);
        }
    }

    /// `DrawCmdLines`
    fn draw_switches(&mut self, game: &Game) {
        let switches = [
            ("Automatic line break: ", self.auto_linebreak),
            ("Command evaluation: ", self.command_evaluation),
            ("Pretty Print: ", self.pretty_print),
        ];
        let count = self.reserved() as usize;
        for (index, (name, is_on)) in (0..).zip(switches.into_iter().take(count)) {
            let rect = self.list.item_rect(&self.window, index);
            if let Some(contents) = &mut self.window.contents {
                contents.clear_rect(&rect);
            }
            let at = (rect.x, rect.y);
            let color = system_color::HEAL;
            self.window.draw_text(game, at, color, name, Align::Left);
            let at = (WIDTH - 16, rect.y);
            let state = if is_on { "[ON]" } else { "[OFF]" };
            let color = system_color::CRITICAL;
            self.window.draw_text(game, at, color, state, Align::Right);
        }
    }

    fn draw_line(&mut self, game: &Game, index: usize) {
        let row = index as i32 + self.reserved();
        let rect = self.list.item_rect(&self.window, row);
        let line = &self.lines[index];
        if line.is_empty() {
            return;
        }
        let number = self.numbers.get(index).copied().unwrap_or(0);
        if number != 0 {
            let digits = self.digits.max(0) as usize;
            let text = format!("{number:0digits$}");
            let at = (rect.x, rect.y);
            let color = system_color::DISABLED;
            self.window.draw_text(game, at, color, &text, Align::Left);
        }
        let at = (rect.x + self.digits * 6 + 6, rect.y);
        let color = system_color::DEFAULT;
        self.window.draw_text(game, at, color, line, Align::Left);
    }
}
