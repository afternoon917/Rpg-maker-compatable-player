//! The call stack of a running event in the debug menu: `src/window_interpreter.cpp`.

use super::cache;
use super::window::Window;
use super::window_varlist::shortened;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::interpreter::EventType;
use crate::engine::scene_debug::states::{CallStackItem, ExecState, call_stack};
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::Align;
use crate::engine::window_selectable::Selectable;
use crate::gfx::rect::Rect;

/// `kExecutionType`
const EXECUTION_TYPES: [&str; 14] = [
    "Action",
    "Touch",
    "Collision",
    "AutoStart",
    "Parallel",
    "Call",
    "BattleStart",
    "BattleParallel",
    "---",
    "---",
    "DeathHandler",
    "Eval",
    "DebugCall",
    "ManiacHook",
];

/// The entries of the second line (`UiSubActionLine`), in the order of `UiAction`
const ACTIONS: [(&str, i32); 2] = [
    ("[Flags]", system_color::HEAL),
    ("WAITING for EV movement", system_color::CRITICAL),
];
const SHOW_FLAGS: usize = 0;
const MOVEMENT_INFO: usize = 1;

/// Lines that are drawn of a stack. Only a damaged saved game has more, and then the window is
/// empty as in the original: it draws no image that is higher than 32767 pixels.
const MAX_STACK: usize = 2048;

pub struct WindowInterpreter {
    pub window: Window,
    pub list: Selectable,
    /// The window over the menu with the patches that the event has switched
    pub flags_window: Window,
    flags_list: Selectable,
    /// Entry of [`ACTIONS`] under the cursor
    action: usize,
    title: String,
    state: ExecState,
    items: Vec<CallStackItem>,
    /// Lines above the stack. 0 before the first drawing.
    head_lines: i32,
    digits_number: usize,
    digits_id: usize,
    digits_page: usize,
    digits_commands: usize,
}

fn digits(number: usize) -> Option<usize> {
    number.checked_ilog10().map(|log| log as usize + 1)
}

impl WindowInterpreter {
    pub fn new(game: &Game, x: i32, y: i32) -> Self {
        let (menu_x, menu_y) = game.env.menu_offset;
        let mut flags_window = Window::new(game, menu_x + 15, menu_y + 16, 288, 208);
        flags_window.visible = false;
        flags_window.active = false;
        Self {
            window: Window::new(game, x, y, 224, 176),
            list: Selectable::new(1),
            flags_window,
            flags_list: Selectable::new(1),
            action: 0,
            title: String::new(),
            state: ExecState::default(),
            items: Vec::new(),
            head_lines: 0,
            digits_number: 0,
            digits_id: 0,
            digits_page: 0,
            digits_commands: 0,
        }
    }

    /// `SetStackState`: drawn with the next [`refresh`](Self::refresh).
    pub fn set_state(&mut self, title: String, mut state: ExecState) {
        let excess = state.frames.len().saturating_sub(MAX_STACK);
        state.frames.drain(..excess);
        self.title = title;
        self.state = state;
    }

    /// `IsValid`: there is an event to show.
    pub fn is_valid(&self) -> bool {
        !self.title.is_empty()
    }

    fn is_action_visible(&self, action: usize) -> bool {
        match action {
            SHOW_FLAGS => self.state.flags.conf_override_active,
            _ => self.state.wait_movement,
        }
    }

    fn has_actions(&self) -> bool {
        (0..ACTIONS.len()).any(|action| self.is_action_visible(action))
    }

    pub fn refresh(&mut self, game: &Game) {
        if self.flags_window.active {
            self.draw_flags(game);
            return;
        }
        self.items = call_stack(game, &self.state);
        let items = self.items.iter();
        let max_id = items.clone().map(|item| item.event_id).fold(10, i32::max);
        let max_page = items.clone().map(|item| item.page_id).fold(0, i32::max);
        let max_count = items.map(|item| item.command_count).max().unwrap_or(0);

        // Sic: the lines of the last drawing
        self.list.item_max = self.items.len() as i32 + self.head_lines;
        self.head_lines = 3;
        if self.has_actions() {
            self.list.item_max += 1;
            self.head_lines += 1;
        }
        // The original computes with the logarithm of 0 for numbers that it does not draw
        self.digits_number = digits(self.items.len()).unwrap_or(0);
        self.digits_id = digits(max_id as usize).unwrap_or(2);
        self.digits_page = digits(max_page as usize).unwrap_or(0);
        self.digits_commands = digits(max_count).unwrap_or(1);

        self.list.create_contents(&mut self.window);
        self.window.clear_contents();
        if !self.is_valid() {
            return;
        }
        self.draw_head(game);
        for index in 0..self.items.len() {
            self.draw_stack_line(game, index);
        }
    }

    pub fn update(&mut self, game: &mut Game) {
        if self.flags_window.active {
            if game.input.is_triggered(Button::Cancel) {
                self.flags_window.active = false;
                self.flags_window.visible = false;
                self.flags_list.set_index(&mut self.flags_window, -1);
            } else {
                self.flags_list.update_window(&mut self.flags_window, game);
            }
            return;
        }
        self.list.update_window(&mut self.window, game);
        if self.list.index != 1 || !self.has_actions() {
            self.action = 0;
            return;
        }
        self.update_actions(game);
        if game.input.is_triggered(Button::Decision) {
            match self.action {
                SHOW_FLAGS => {
                    self.flags_window.active = true;
                    self.flags_window.visible = true;
                    self.refresh(game);
                    system::se_play_system(game, Sfx::Decision);
                }
                MOVEMENT_INFO => system::se_play_system(game, Sfx::Buzzer),
                _ => {}
            }
        }
    }

    /// `UiSubActionLine::Update`
    fn update_actions(&mut self, game: &mut Game) {
        if !self.is_action_visible(self.action) {
            return;
        }
        let count = ACTIONS.len();
        let mut index = self.action;
        if game.input.is_repeated(Button::Right) {
            index += 1;
            while index != self.action {
                if index >= count {
                    index = 0;
                }
                if self.is_action_visible(index) {
                    break;
                }
                index += 1;
            }
        }
        if game.input.is_repeated(Button::Left) {
            // `index - 1`, from the first one to the last one
            let mut next = index.checked_sub(1);
            while next != Some(self.action) {
                let at = next.unwrap_or(count - 1);
                next = Some(at);
                if self.is_action_visible(at) {
                    break;
                }
                next = at.checked_sub(1);
            }
            index = next.unwrap_or(count - 1);
        }
        if index != self.action {
            self.action = index;
            system::se_play_system(game, Sfx::Cursor);
        }
        let before = ACTIONS.iter().take(self.action);
        let offset: i32 = before.map(|(text, _)| (text.len() as i32 + 1) * 6).sum();
        let width = (ACTIONS[self.action].0.len() as i32 + 1) * 6 + 2;
        let rect = self.window.cursor_rect;
        self.window.cursor_rect = Rect::new(rect.x + offset, rect.y, width, rect.height);
    }

    fn text(&mut self, game: &Game, at: (i32, i32), color: i32, text: &str) {
        self.window.draw_text(game, at, color, text, Align::Left);
    }

    /// The rectangle of a line, cleared
    fn line(&mut self, index: i32) -> Rect {
        let rect = self.list.item_rect(&self.window, index);
        if let Some(contents) = &mut self.window.contents {
            contents.clear_rect(&rect);
        }
        rect
    }

    /// `DrawDescriptionLines`
    fn draw_head(&mut self, game: &Game) {
        let rect = self.line(0);
        let title = std::mem::take(&mut self.title);
        self.text(game, (rect.x, rect.y), system_color::DEFAULT, &title);
        self.title = title;

        let rect = self.line(1);
        let system = cache::system_or_black(game, false);
        let mut x = rect.x;
        for (action, (text, color)) in ACTIONS.into_iter().enumerate() {
            if !self.is_action_visible(action) {
                continue;
            }
            // Underlined, with a shadow
            let line = Rect::new(x, rect.y + 12, text.len() as i32 * 6, 1);
            if let Some(contents) = &mut self.window.contents {
                let shadow = Rect::new(line.x + 1, line.y + 1, line.width, line.height);
                contents.fill_rect(&shadow, system.color_at(18, 34));
            }
            self.text(game, (x, rect.y), color, text);
            if let Some(contents) = &mut self.window.contents {
                let at = (color % 10 * 16 + 2, color / 10 * 16 + 48 + 15);
                contents.fill_rect(&line, system.color_at(at.0, at.1));
            }
            x += (text.len() as i32 + 1) * 6;
        }

        let rect = self.line(2);
        let at = (rect.x, rect.y);
        if let Some(item) = self.items.first() {
            let kind = EXECUTION_TYPES.get(item.execution as usize);
            let kind = kind.copied().unwrap_or("");
            self.text(game, at, system_color::DEFAULT, "(");
            self.text(game, (rect.x + 6, rect.y), system_color::HEAL, kind);
            let end = (rect.x + 6 * (kind.len() as i32 + 1), rect.y);
            self.text(game, end, system_color::DEFAULT, ")");
        }
        let middle = (rect.x + rect.width / 2, rect.y);
        self.text(game, middle, system_color::DEFAULT, "Stack Size: ");
        let right = (self.window.width - 16, rect.y);
        let size = self.items.len().to_string();
        let color = system_color::CRITICAL;
        self.window
            .draw_text(game, right, color, &size, Align::Right);
    }

    fn draw_stack_line(&mut self, game: &Game, index: usize) {
        let rect = self.line(index as i32 + self.head_lines);
        let item = &self.items[index];
        let (number, id, page) = (self.digits_number, self.digits_id, self.digits_page);
        let count = self.digits_commands;
        let position = format!("[{:0number$}]", self.items.len() - index);

        let mut color = system_color::DEFAULT;
        let (event_id, page_id) = (item.event_id, item.page_id);
        let event = match item.source {
            EventType::MapEvent => {
                if item.map_has_changed {
                    color = system_color::KNOCKOUT;
                }
                if page_id > 0 {
                    format!("EV{event_id:0id$}[{page_id:0page$}]")
                } else {
                    format!("EV{event_id:0id$}")
                }
            }
            EventType::CommonEvent => format!("CE{event_id:0id$}"),
            EventType::BattleEvent => format!("BE{event_id:0id$}"),
            EventType::None => {
                color = system_color::KNOCKOUT;
                let width = id + 2;
                format!("{:0width$}", 0)
            }
        };
        let id_width = id as i32 + 3 + if page > 0 { page as i32 + 2 } else { 0 };
        let longest = 28 - number as i32 - id_width - count as i32 * 2;
        let name = if item.name.len() as i32 > longest {
            shortened(&item.name, longest - 3)
        } else {
            item.name.clone()
        };
        let commands = format!(
            "{:0count$}/{:0count$}",
            item.current_command, item.command_count
        );

        let gray = system_color::DISABLED;
        self.text(game, (rect.x, rect.y), gray, &position);
        let x = rect.x + number as i32 * 6 + 16;
        self.text(game, (x, rect.y), color, &event);
        let x = rect.x + (number as i32 + id_width) * 6 + 16;
        self.text(game, (x, rect.y), system_color::DEFAULT, &name);
        let right = (self.window.width - 16, rect.y);
        let color = system_color::DEFAULT;
        (self.window).draw_text(game, right, color, &commands, Align::Right);
    }

    /// `DrawRuntimeFlagsWindow`
    fn draw_flags(&mut self, game: &Game) {
        let (flags, config) = (&self.state.flags, &game.env.config);
        let database = &game.env.db.system;
        let patches = [
            (
                "rpg2k3_cmds",
                config.patch_rpg2k3_commands,
                flags.patch_rpg2k3_cmds_on,
                flags.patch_rpg2k3_cmds_off,
            ),
            (
                "dynrpg",
                config.patch_dynrpg,
                flags.patch_dynrpg_on,
                flags.patch_dynrpg_off,
            ),
            (
                "maniac",
                config.patch_maniac != 0,
                flags.patch_maniac_on,
                flags.patch_maniac_off,
            ),
            (
                "keypatch",
                config.patch_key_patch,
                flags.patch_keypatch_on,
                flags.patch_keypatch_off,
            ),
            (
                "destiny",
                config.patch_destiny,
                flags.patch_destiny_on,
                flags.patch_destiny_off,
            ),
            (
                "common_this_event",
                config.patch_common_this_event,
                flags.patch_common_this_event_on,
                flags.patch_common_this_event_off,
            ),
            (
                "unlock_pics",
                config.patch_unlock_pics,
                flags.patch_unlock_pics_on,
                flags.patch_unlock_pics_off,
            ),
            (
                "rpg2k_battle_system",
                database.easyrpg_use_rpg2k_battle_system,
                flags.use_rpg2k_battle_system_on,
                flags.use_rpg2k_battle_system_off,
            ),
        ];

        let window = &mut self.flags_window;
        self.flags_list.create_contents(window);
        let rect = self.flags_list.item_rect(window, 0);
        let at = (rect.x, rect.y);
        let color = system_color::HEAL;
        window.draw_text(game, at, color, "Interpreter Flags:", Align::Left);
        let at = (rect.x + 19 * 6, rect.y);
        window.draw_text(game, at, system_color::DEFAULT, &self.title, Align::Left);

        let switched = patches
            .into_iter()
            .filter_map(|(name, is_active, on, off)| {
                let is_overridden = (flags.conf_override_active && (on || off)).then_some(on);
                is_overridden.map(|is_overridden| (name, is_active, is_overridden))
            });
        let state = |is_on| if is_on { "[ON]" } else { "[OFF]" };
        for (row, (name, is_active, is_overridden)) in (1..).zip(switched) {
            let rect = self.flags_list.item_rect(window, row);
            if let Some(contents) = &mut window.contents {
                contents.clear_rect(&rect);
            }
            let name = format!("{name}:");
            let at = (rect.x, rect.y);
            window.draw_text(game, at, system_color::DEFAULT, &name, Align::Left);
            let mut right = |from_right: i32, color: i32, text: &str| {
                let at = (window.width - from_right, rect.y);
                window.draw_text(game, at, color, text, Align::Right);
            };
            right(16, system_color::CRITICAL, state(is_overridden));
            let arrow = if is_overridden { 40 } else { 48 };
            right(arrow, system_color::DEFAULT, "->");
            right(arrow + 16, system_color::DISABLED, state(is_active));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::command_list::CommandList;
    use crate::engine::interpreter::Frame;
    use crate::engine::testing;
    use crate::lcf::SaveEventExecFrame;

    /// Numbers that only a damaged saved game has. The original ends with some of them: it makes
    /// a text from the missing name of a kind of execution, and numbers with less than no digits.
    #[test]
    fn a_damaged_stack() {
        let mut game = testing::game(vec![]);
        let numbers = [0, 1, -1, 9999, i32::MAX, i32::MIN];
        for info in [0x0F, 0x1E, 0x2F, 0x4E, 0x15, -1, i32::MAX, i32::MIN] {
            for id in numbers {
                let frames = numbers.map(|number| Frame {
                    data: SaveEventExecFrame {
                        maniac_event_info: info,
                        event_id: id,
                        maniac_event_id: number,
                        maniac_event_page_id: id,
                        current_command: number,
                        ..Default::default()
                    },
                    commands: CommandList::new(vec![Default::default(); 12]),
                });
                game.map.foreground.stack = frames.to_vec();
                let mut window = WindowInterpreter::new(&game, 96, 32);
                window.set_state("Foreground".into(), ExecState::foreground(&game));
                window.refresh(&game);
                assert_eq!(window.list.item_max, 6);
                window.refresh(&game);
                assert_eq!(window.list.item_max, 6 + 3);
            }
        }
    }
}
