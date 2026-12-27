//! The message window: `src/window_message.cpp`. Its state decides how long a message takes,
//! so all of it is here.
//!
//! While a function here runs, the window is taken out of the game and gets `&Game`.

use std::collections::VecDeque;

use super::async_op::AsyncOp;
use super::character::screen_y;
use super::font::{self, Ink, Unit, system_color};
use super::game::{CharId, Game};
use super::input::Button;
use super::interpreter::{self, commands_message};
use super::message::{parse_color, parse_param, parse_param_list};
use super::pending_message::PendingMessage;
use super::system::{self, Sfx};
use super::text_draw;
use super::variables::Op;
use super::view::cache;
use super::view::list::{Id, priority};
use super::view::window::Window;
use super::view::window_base::item_color;
use super::view::window_gold::WindowGold;
use super::window_number_input::WindowNumberInput;
use super::window_selectable::Selectable;
use crate::fontfile::face::Shaped;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;
use crate::lcf::BattleCommands;

/// `message_animation_frames`: opening and closing
const ANIMATION_FRAMES: i32 = 7;
const LINES_PER_PAGE: i32 = 4;
const GOLD_WIDTH: i32 = 88;
const GOLD_HEIGHT: i32 = 32;
const HEIGHT: i32 = 80;

/// The face on the left with the space around it
const FACE_WIDTH: i32 = 8 + 48 + 16;
const FACE_LEFT: (i32, i32) = (8, 8);
const FACE_RIGHT: (i32, i32) = (248, 8);
/// How far choices are moved to the right
const CHOICE_INDENT: i32 = 12;

/// Other modules ask the functions of `message`.
pub struct WindowMessage {
    /// Its `pause` waits for a button, at the end of a page or at `\!`.
    pub window: Window,
    pub gold: WindowGold,
    pub(super) pending_message: PendingMessage,
    /// The message ended in this frame. A foreground event can show the next one already.
    close_started_this_frame: bool,
    close_finished_this_frame: bool,
    pub number_input: WindowNumberInput,
    /// Its index is -1 while there is nothing to choose.
    choices: Selectable,
    /// Lines end with `\n` and pages with `\f`.
    text: Vec<char>,
    /// Next character of `text`
    text_index: usize,
    /// Frames until the text goes on
    wait_count: i32,
    /// `\s[]`, from 1 to 20: slower with higher numbers
    speed: i32,
    /// `\>`, up to the end of the line
    instant_speed: bool,
    /// `\^`: the page ends without a button.
    kill_page: bool,
    line_char_counter: i32,
    prev_char_printable: bool,
    prev_char_waited: bool,
    /// Where the next character is drawn
    contents_x: i32,
    contents_y: i32,
    /// `\c[]`, a color of the system graphic
    text_color: i32,
    /// How often a cursor has moved: [`with_window`] plays the sounds.
    cursor_moves: i32,
    /// Lines of the page that are finished
    line_count: usize,
    /// The font of the page, which stays when the system graphic changes meanwhile
    pub page_font: font::Font,
    /// `shape_ret`: glyphs of the text before `text_index` that are not drawn yet, for fonts that
    /// shape texts
    shaped: VecDeque<Shaped>,
}

impl WindowMessage {
    fn new(game: &Game) -> Self {
        let (screen_width, screen_height) = (game.env.screen_width, game.env.screen_height);
        let (menu_x, menu_y) = game.env.menu_offset;
        let mut window = Window::new(game, menu_x, screen_height - HEIGHT, 320, HEIGHT);
        let mut number_input = WindowNumberInput::new(game);
        number_input.window.visible = false;
        let gold_x = screen_width - menu_x - GOLD_WIDTH;
        let mut gold = WindowGold::new(game, gold_x, menu_y, GOLD_WIDTH, GOLD_HEIGHT);
        gold.window.visible = false;
        window.create_full_contents();
        if is_transparent(game) {
            window.back_opacity = 160;
            window.keep_background = true;
        }
        gold.window.back_opacity = window.back_opacity;
        window.visible = false;
        window.z = priority::WINDOW + 100;
        Self {
            window,
            gold,
            pending_message: PendingMessage::default(),
            close_started_this_frame: false,
            close_finished_this_frame: false,
            number_input,
            choices: Selectable::new(1),
            text: Vec::new(),
            text_index: 0,
            wait_count: 0,
            speed: 1,
            instant_speed: false,
            kill_page: false,
            line_char_counter: 0,
            prev_char_printable: false,
            prev_char_waited: true,
            contents_x: 0,
            contents_y: 0,
            text_color: system_color::DEFAULT,
            cursor_moves: 0,
            line_count: 0,
            page_font: font::Font::default(),
            shaped: VecDeque::new(),
        }
    }
}

/// Windows of RPG Maker 2003 can be transparent. Before version 1.11 those of maps are not when
/// battles are of the traditional kind.
fn is_transparent(game: &Game) -> bool {
    let battle = &game.env.db.battlecommands;
    let is_traditional = battle.battle_type == BattleCommands::BATTLE_TYPE_TRADITIONAL;
    game.env.is_rpg2k3()
        && battle.transparency == BattleCommands::TRANSPARENCY_TRANSPARENT
        && (game.env.is_rpg2k3_e() && !game.is_battle_running() || !is_traditional)
}

/// `Game_Message::GetRealPosition`: 0 for the top, 1 for the middle, 2 for the bottom
fn real_position(game: &Game) -> i32 {
    if game.is_battle_running() {
        return match game.env.has_rpg2k_battle_system() {
            true => 2,
            false => 0,
        };
    }
    let data = &game.system.data;
    if data.message_prevent_overlap == 0 {
        return data.message_position;
    }
    // Where it does not hide the player
    const UPPER: i32 = 16 * 7;
    const LOWER: i32 = 16 * 10;
    let y = screen_y(game, CharId::Player, true);
    match data.message_position {
        0 if y > UPPER => 0,
        0 => 2,
        1 if y <= UPPER => 2,
        1 if y >= LOWER => 0,
        1 => 1,
        _ if y >= LOWER => 0,
        _ => 2,
    }
}

/// One unit of the text (`Utils::TextNext`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Char(char),
    /// The letter of a command after the escape character
    Command(char),
    /// `$A`: a symbol of the extra font, the number of its picture
    Exfont(u32),
}

impl WindowMessage {
    /// `IsMessagePending`
    pub fn is_message_pending(&self) -> bool {
        self.window.visible && !self.window.is_closing()
    }

    /// `GetAllowNextMessage`
    pub fn allows_next_message(&self, foreground: bool) -> bool {
        let is_active = self.window.visible || self.close_finished_this_frame;
        !is_active || (foreground && self.close_started_this_frame)
    }

    /// `StartMessageProcessing`
    fn start(&mut self, game: &Game, message: PendingMessage) {
        self.text.clear();
        self.text_index = 0;
        self.pending_message = message;
        if !self.pending_message.is_active() {
            return;
        }
        let mut lines = 0;
        let text = &mut self.text;
        let mut append = |line: &str| {
            let without_end = line.strip_suffix('\x0C');
            text.extend(without_end.unwrap_or(line).chars());
            // The end of a page alone is no line of its own, but counts as one.
            if line.is_empty() || text.last() != Some(&'\n') {
                text.push('\n');
            }
            lines += 1;
            if lines == LINES_PER_PAGE || without_end.is_some() {
                text.push('\x0C');
                lines = 0;
            }
        };
        if self.pending_message.word_wrapped {
            // The font of the game, also before the first page has one
            let font = font::Font::current(&game.env, &game.system.data);
            let limit = self.window.width - 24;
            for line in &self.pending_message.texts {
                text_draw::word_wrap(&font, line, limit, &mut append);
            }
        } else {
            for line in &self.pending_message.texts {
                append(line);
            }
        }
        if self.text.last() != Some(&'\x0C') {
            self.text.push('\x0C');
        }
        let choices = self.pending_message.choice_count() as i32;
        self.choices.item_max = choices.min(LINES_PER_PAGE);

        let is_open = self.window.visible || game.is_battle_running();
        self.window.open(if is_open { 0 } else { ANIMATION_FRAMES });
        self.insert_new_page(game);
    }

    /// `SetIndex`: the choice under the cursor, -1 without a choice
    fn set_index(&mut self, game: &Game, index: i32) {
        self.choices.set_index(&mut self.window, index);
        self.update_cursor(game);
    }

    /// `UpdateCursorRect`
    fn update_cursor(&mut self, game: &Game) {
        self.window.cursor_rect = if self.choices.index >= 0 {
            let line = self.pending_message.choice_start.unwrap_or(0) as i32;
            let (contents_width, _) = self.window.contents_size();
            let (left, width) = match self.has_face(game) {
                true => (self.text_left(game), contents_width - 4 - FACE_WIDTH),
                false => (0, contents_width - 4),
            };
            Rect::new(left + 2, (line + self.choices.index) * 16, width, 16)
        } else {
            Rect::default()
        };
    }

    /// `IsFaceEnabled`
    fn has_face(&self, game: &Game) -> bool {
        self.pending_message.enable_face && !game.system.data.face_name.is_empty()
    }

    /// Where lines begin: next to a face on the left
    fn text_left(&self, game: &Game) -> i32 {
        match self.has_face(game) && !game.system.data.face_right {
            true => FACE_WIDTH,
            false => 0,
        }
    }

    fn insert_new_page(&mut self, game: &Game) {
        self.window.clear_contents();
        self.set_index(game, -1);
        self.window.set_pause(false);
        self.number_input.window.active = false;
        self.number_input.window.visible = false;
        self.kill_page = false;
        self.line_count = 0;
        self.text_color = system_color::DEFAULT;
        self.speed = 1;
        self.instant_speed = false;
        self.prev_char_printable = false;
        self.prev_char_waited = true;
        self.page_font = font::Font::current(&game.env, &game.system.data);

        let (_, menu_y) = game.env.menu_offset;
        let space = game.env.screen_height - HEIGHT;
        match real_position(game) {
            0 => self.window.y = menu_y,
            1 => self.window.y = space / 2,
            2 => self.window.y = space - menu_y,
            // It stays where it was
            _ => {}
        }
        self.set_opacity(game);

        let data = &game.system.data;
        if self.has_face(game) {
            let at = match data.face_right {
                true => FACE_RIGHT,
                false => FACE_LEFT,
            };
            (self.window).draw_face(game, &data.face_name, data.face_id, at, data.face_flip);
        }
        self.contents_x = self.text_left(game);
        if self.pending_message.choice_start == Some(0) {
            self.contents_x += CHOICE_INDENT;
        }
        self.contents_y = 2;

        if self.pending_message.num_input_digits > 0 && self.pending_message.texts.is_empty() {
            self.start_number_input(game);
        }
        self.line_char_counter = 0;
        // With it as the first character it opens together with the message
        let is_first = matches!(
            self.token(game, self.text_index),
            Some((Token::Command('$'), _))
        );
        if self.pending_message.show_gold_window || is_first {
            self.show_gold(game);
        }
    }

    /// How transparent the message and the gold are
    fn set_opacity(&mut self, game: &Game) {
        // `IsMessageTransparent`
        let is_battle_of_2000 = game.is_battle_running() && game.env.has_rpg2k_battle_system();
        let is_hidden = game.system.data.message_transparent != 0 && !is_battle_of_2000;
        let (window, gold) = (&mut self.window, &mut self.gold.window);
        window.opacity = if is_hidden { 0 } else { 255 };
        gold.back_opacity = if is_hidden { 0 } else { window.back_opacity };
        let battle = &game.env.db.battlecommands;
        let is_traditional = battle.battle_type == BattleCommands::BATTLE_TYPE_TRADITIONAL;
        if game.env.is_rpg2k()
            || battle.transparency == BattleCommands::TRANSPARENCY_OPAQUE
            || (!game.env.is_rpg2k3_e() && is_traditional)
        {
            gold.back_opacity = 255;
        }
        if game.env.is_rpg2k3() {
            gold.background_alpha = is_hidden;
            gold.keep_background = window.keep_background && !is_hidden;
        }
    }

    /// `ShowGoldWindow`
    fn show_gold(&mut self, game: &Game) {
        if game.is_battle_running() {
            return;
        }
        let window = &mut self.gold.window;
        if !window.visible {
            let (_, menu_y) = game.env.menu_offset;
            window.y = match self.window.y {
                0 => game.env.screen_height - menu_y - GOLD_HEIGHT,
                _ => menu_y,
            };
            window.open(ANIMATION_FRAMES);
        } else if window.is_closing() {
            window.open(0);
        }
        self.gold.refresh(game);
    }

    fn on_finish_page(&mut self, game: &Game) {
        if self.pending_message.choice_count() > 0 {
            self.set_index(game, 0);
        } else if self.pending_message.num_input_digits > 0 {
            self.start_number_input(game);
        } else if !self.kill_page {
            let fast_forward = Button::DebugMessageFastForward;
            if !(can_fast_forward(game) && game.input.is_pressed(fast_forward)) {
                self.window.set_pause(true);
            }
        }
        self.line_count = 0;
        self.kill_page = false;
        self.line_char_counter = 0;
    }

    fn start_number_input(&mut self, game: &Game) {
        let left = self.text_left(game);
        let input = &mut self.number_input;
        input.set_max_digits(game, self.pending_message.num_input_digits);
        if game.env.is_patch_dynrpg() {
            let value = game.variables.get(self.pending_message.num_input_variable);
            input.set_number(game, value.max(0));
        }
        let (menu_x, _) = game.env.menu_offset;
        input.window.x = match left {
            0 => self.window.x,
            left => menu_x + left,
        };
        input.window.y = self.window.y + self.contents_y - 2;
        input.window.active = true;
        input.window.visible |= self.window.visible && !self.window.is_animated();
        self.cursor_moves += input.update(game);
    }

    /// `FinishMessageProcessing`
    fn finish(&mut self, game: &Game) {
        self.text.clear();
        self.text_index = 0;
        self.window.set_pause(false);
        self.kill_page = false;
        self.line_char_counter = 0;
        self.set_index(game, -1);
        self.pending_message = PendingMessage::default();
        let number_window = &mut self.number_input.window;
        if number_window.visible {
            number_window.active = false;
            number_window.visible = false;
        }
        let frames = match game.is_battle_running() {
            true => 0,
            false => ANIMATION_FRAMES,
        };
        self.window.close(frames);
        self.close_started_this_frame = true;
        // As in RPG_RT, which does this at the end of a frame
        self.window.update_animation();
        if self.gold.window.visible {
            self.gold.window.close(frames);
            self.gold.window.update(game);
        }
    }

    /// `Update` of all three windows
    fn update_windows(&mut self, game: &Game) {
        self.window.update(game);
        self.cursor_moves += self.choices.update(&mut self.window, &game.input);
        self.update_cursor(game);
        self.cursor_moves += self.number_input.update(game);
        self.gold.window.update(game);
    }

    /// The token at a place in the text, with the place after it. `None` at the end.
    fn token(&self, game: &Game, at: usize) -> Option<(Token, usize)> {
        let character = *self.text.get(at)?;
        let next = self.text.get(at + 1).copied();
        Some(match next {
            Some('[') if character == '$' && game.env.is_patch_maniac() => {
                let (numbers, at) = parse_param_list(game, &self.text, at + 1);
                (Token::Exfont(text_draw::exfont_glyph_at(numbers)), at)
            }
            Some(letter @ ('a'..='z' | 'A'..='Z')) if character == '$' => {
                let glyph = text_draw::exfont_glyph(letter).unwrap_or_default();
                (Token::Exfont(glyph), at + 2)
            }
            // A backslash at the end of a line does not hide the end
            Some(next) if character == game.env.escape_char => match next {
                _ if next.is_ascii_control() || next == character => (Token::Char(next), at + 2),
                _ => (Token::Command(next), at + 2),
            },
            _ => (Token::Char(character), at + 1),
        })
    }

    /// `UpdateMessage`: shows characters until one has to wait. True at the end of the text.
    fn update_text(&mut self, game: &Game) -> bool {
        let input = &game.input;
        let mut instant_speed_forced = can_fast_forward(game)
            && (input.is_pressed(Button::Shift)
                || input.is_pressed(Button::DebugMessageFastForward));
        self.instant_speed |= instant_speed_forced;
        let system = cache::system_or_black(game, false);

        loop {
            if self.wait_count > 0 {
                self.wait_count -= 1;
                return false;
            }
            if let Some(&glyph) = self.shaped.front() {
                if self.draw_shaped(&system, &glyph) {
                    self.shaped.pop_front();
                }
                continue;
            }
            if self.window.pause || self.choices.index >= 0 || self.number_input.window.active {
                return false;
            }
            let Some((token, next)) = self.token(game, self.text_index) else {
                return true;
            };
            let start = std::mem::replace(&mut self.text_index, next);
            match token {
                Token::Exfont(glyph) => {
                    if !self.draw_glyph(&system, glyph, true) {
                        self.text_index = start;
                    }
                }
                Token::Char('\x0C') => {
                    if self.text_index != self.text.len() {
                        self.insert_new_page(game);
                        self.wait_count = 1;
                    }
                }
                Token::Char('\n') => {
                    self.end_line(game);
                    if !instant_speed_forced {
                        self.instant_speed = false;
                    }
                }
                Token::Char(character) if character.is_ascii_control() => {}
                Token::Char(character) if self.page_font.can_shape() => {
                    self.shape_text(game, character);
                }
                Token::Char(character) => {
                    if !self.draw_glyph(&system, character.into(), false) {
                        self.text_index = start;
                    }
                }
                Token::Command(letter) => {
                    self.command(game, letter);
                    instant_speed_forced &= letter != '<';
                }
            }
        }
    }

    /// Shapes the text up to the next command, symbol or end of a line. `first` is before
    /// `text_index`.
    fn shape_text(&mut self, game: &Game, first: char) {
        let mut text = vec![first.into()];
        let mut at = self.text_index;
        while let Some((token, next)) = self.token(game, at) {
            match token {
                // Sic: what is before it is shown again
                Token::Char('\0') => break,
                Token::Char(character)
                    if !character.is_ascii_control()
                        && next == at + 1
                        && next != self.text.len() =>
                {
                    text.push(character.into());
                    at = next;
                }
                _ => {
                    self.text_index = at;
                    break;
                }
            }
        }
        self.shaped = self.page_font.shape(&text).into();
    }

    fn end_line(&mut self, game: &Game) {
        let end_page = self.text.get(self.text_index) == Some(&'\x0C');
        let mut wait_frames = 0;
        if self.instant_speed {
            // RPG_RT always waits here at the end of a page.
            wait_frames = if end_page { 2 } else { 0 };
        } else if !self.prev_char_printable {
            wait_frames = 1 + i32::from(end_page);
        }
        self.insert_new_line(game);
        self.line_char_counter = 0;
        self.prev_char_printable = false;
        self.prev_char_waited = true;
        if end_page {
            self.on_finish_page(game);
        }
        self.wait_count = wait_frames;
    }

    /// The commands of a text that do not insert something
    fn command(&mut self, game: &Game, letter: char) {
        match letter {
            // The color
            'c' | 'C' => {
                (self.text_color, self.text_index) = parse_color(game, &self.text, self.text_index);
                self.wait_for_non_printable(0);
            }
            's' | 'S' => {
                let speed;
                (speed, self.text_index) = parse_param(game, &self.text, self.text_index, 'S');
                self.wait_for_non_printable(0);
                self.speed = speed.clamp(1, 20);
            }
            // Half of a space
            '_' => {
                let space = text_draw::size(&self.page_font, " ").width;
                self.contents_x = self.contents_x.wrapping_add(space / 2);
                self.wait_for_character(1);
            }
            '!' => {
                self.wait_for_non_printable(0);
                self.window.set_pause(true);
            }
            '^' => {
                self.kill_page = true;
                self.wait_for_non_printable(self.speed);
            }
            '>' => {
                self.wait_for_non_printable(0);
                self.instant_speed = true;
            }
            '<' => {
                self.instant_speed = false;
                self.wait_for_non_printable(self.speed);
            }
            // A quarter of a second, and longer at slow speeds as in RPG_RT
            '.' => self.wait_for_non_printable(16 + (self.speed - 16).clamp(0, 4)),
            '|' => self.wait_for_non_printable(61),
            '$' => {
                self.show_gold(game);
                self.wait_for_non_printable(self.speed);
            }
            _ => self.wait_for_non_printable(self.speed),
        }
    }

    /// `InsertNewLine`, without the values that `end_line` sets
    fn insert_new_line(&mut self, game: &Game) {
        self.contents_x = self.text_left(game);
        self.contents_y += 16;
        self.line_count += 1;
        let pending = &self.pending_message;
        let start = pending.choice_start.unwrap_or(usize::MAX);
        if let Some(choice) = self.line_count.checked_sub(start) {
            if pending.choice_reset_color {
                let is_enabled = pending.choice_enabled.get(choice) == Some(&true);
                self.text_color = item_color(is_enabled);
            }
            self.contents_x += CHOICE_INDENT;
        }
    }

    /// `DrawGlyph`. False if the character has to wait for a frame first.
    fn draw_glyph(&mut self, system: &Bitmap, glyph: u32, is_exfont: bool) -> bool {
        let unit = Unit { glyph, is_exfont };
        let pixels = self.page_font.size(unit).width;
        self.draw_with(system, pixels, |font, contents, at, ink| {
            font.render(contents, at, unit, ink)
        })
    }

    /// The same for a glyph of a shaped text
    fn draw_shaped(&mut self, system: &Bitmap, glyph: &Shaped) -> bool {
        self.draw_with(system, glyph.advance, |font, contents, at, ink| {
            font.render_shaped(contents, at, glyph, ink)
        })
    }

    /// `render` draws the character, which has a width of `pixels`, and returns where the next one
    /// is.
    fn draw_with(
        &mut self,
        system: &Bitmap,
        pixels: i32,
        render: impl FnOnce(&font::Font, &mut Bitmap, (i32, i32), Ink) -> i32,
    ) -> bool {
        if units(pixels) >= 2 && self.prev_char_printable && !self.prev_char_waited {
            self.prev_char_waited = true;
            self.line_char_counter += 1;
            self.wait_count = 1;
            return false;
        }
        let mut advance = pixels;
        if let Some(contents) = &mut self.window.contents {
            let at = (self.contents_x, self.contents_y);
            let ink = Ink::System(system, self.text_color);
            advance = render(&self.page_font, contents, at, ink);
        }
        self.contents_x = self.contents_x.wrapping_add(advance);
        self.wait_for_character(units(advance));
        true
    }

    /// `SetWaitForCharacter`: `width` is 1 for narrow characters, 2 for wide ones.
    fn wait_for_character(&mut self, width: i32) {
        let mut frames = 0;
        if !self.instant_speed && width > 0 {
            let rest = &self.text[self.text_index..];
            // The glyph that is drawn now is still there
            let is_last = self.shaped.len() <= 1;
            if is_last && (rest.len() <= 1 || rest.starts_with(&['\n', '\x0C'])) {
                frames = 2;
            } else if self.speed > 1 {
                frames = self.speed * width / 2 + 1;
            } else {
                // Every second narrow character waits, and the last one of a line.
                let is_last = is_last && rest.first() == Some(&'\n');
                let waits = self.line_char_counter & 1 != 0 || is_last;
                frames = width / 2 + i32::from(width & 1 != 0 && waits);
            }
        }
        self.prev_char_waited = self.instant_speed || frames > 0;
        self.prev_char_printable = true;
        self.wait_count = frames;
        self.count_character(width);
    }

    /// `SetWaitForNonPrintable`
    fn wait_for_non_printable(&mut self, mut frames: i32) {
        if !self.instant_speed {
            if self.speed <= 1 {
                frames += self.line_char_counter & 1;
            }
            self.wait_count = frames;
        }
        self.prev_char_waited = self.instant_speed || frames > 0;
        self.prev_char_printable = false;
        if self.line_char_counter > 0 {
            self.count_character(1);
        }
    }

    /// `IncrementLineCharCounter`: goes on to an even number after everything but a narrow
    /// character at speed 1.
    fn count_character(&mut self, width: i32) {
        if width == 1 && self.speed <= 1 {
            self.line_char_counter += 1;
        } else {
            self.line_char_counter = (self.line_char_counter & !1) + 2;
        }
    }
}

/// `get_width`: 1 for a narrow character, 2 for a wide one, more for those of large fonts
fn units(pixels: i32) -> i32 {
    match pixels {
        1.. => (pixels - 1) / 6 + 1,
        _ => 0,
    }
}

/// In the debug mode, and when `Set game option` of the Maniac patch allows it
fn can_fast_forward(game: &Game) -> bool {
    game.env.debug_flag || game.system.options.fast_forward_text
}

/// The constructor, in every new map scene. Clears the face.
pub fn create(game: &mut Game) {
    system::clear_message_face(game);
    game.message.window = Some(WindowMessage::new(game));
    for id in [Id::MessageWindow, Id::NumberInputWindow, Id::GoldWindow] {
        game.view.list.add(id);
    }
}

/// `Scene_Battle::CreateUi`: the window of a battle, which takes the place of that of the map
/// until [`Message::leave_battle`](super::message::Message::leave_battle). Clears the face.
pub fn create_in_battle(game: &mut Game) {
    system::clear_message_face(game);
    let mut window = WindowMessage::new(game);
    // Where the screen of 240 lines ends, until the first page places it
    window.window.y = game.env.menu_offset.1 + 240 - HEIGHT;
    game.message.enter_battle(window);
    for id in [Id::MessageWindow, Id::NumberInputWindow, Id::GoldWindow] {
        game.view.list.add(id);
    }
}

/// Calls a method of the window with the rest of the game.
fn with_window<T>(
    game: &mut Game,
    method: impl FnOnce(&mut WindowMessage, &Game) -> T,
) -> Option<T> {
    let mut window = game.message.window.take()?;
    let result = method(&mut window, game);
    let moves = std::mem::take(&mut window.cursor_moves);
    game.message.window = Some(window);
    system::play_cursor_moves(game, moves);
    Some(result)
}

/// `StartMessageProcessing`
pub fn start_message_processing(game: &mut Game, message: PendingMessage) {
    with_window(game, |window, game| window.start(game, message));
}

pub fn finish_message_processing(game: &mut Game) {
    with_window(game, WindowMessage::finish);
}

pub fn update(game: &mut Game) -> Option<AsyncOp> {
    let is_open = with_window(game, |message, game| {
        message.close_started_this_frame = false;
        let was_closing = message.window.is_closing();
        message.update_windows(game);
        message.close_finished_this_frame = was_closing && !message.window.is_closing();
        message.window.visible && !message.window.is_animated()
    })?;
    if !is_open {
        return None;
    }

    let window = game.message.window.as_mut()?;
    if window.wait_count > 0 {
        window.wait_count -= 1;
        return None;
    }
    let decision = game.input.is_triggered(Button::Decision)
        || (game.system.options.message_mouse && game.input.is_triggered(Button::MouseLeft));
    let cancel = game.input.is_triggered(Button::Cancel);
    if window.window.pause {
        if !decision && !cancel {
            return None;
        }
        window.window.set_pause(false);
    }
    let mut op = None;
    if window.choices.index >= 0 {
        op = input_choice(game, decision, cancel);
        if game.message.window.as_ref()?.choices.index >= 0 {
            return op;
        }
    }
    if game.message.window.as_ref()?.number_input.window.active {
        input_number(game, decision);
        if !decision {
            return op;
        }
    }
    with_window(game, |window, game| {
        if window.update_text(game) {
            window.finish(game);
        }
    });
    op
}

/// `InputChoice`: after an answer the index is -1.
fn input_choice(game: &mut Game, decision: bool, cancel: bool) -> Option<AsyncOp> {
    let window = game.message.window.as_ref()?;
    let index = window.choices.index;
    let is_enabled = window.pending_message.choice_enabled[index as usize];
    let cancel_type = window.pending_message.choice_cancel_type;
    let continuation = window.pending_message.choice_continuation;
    let result = if cancel && cancel_type > 0 {
        system::se_play_system(game, Sfx::Cancel);
        cancel_type - 1
    } else if decision && !cancel {
        if !is_enabled {
            system::se_play_system(game, Sfx::Buzzer);
            return None;
        }
        system::se_play_system(game, Sfx::Decision);
        index
    } else {
        return None;
    };
    let op = continuation.and_then(|continuation| {
        commands_message::continue_after_choice(game, continuation, result)
    });
    game.message.window.as_mut()?.choices.index = -1;
    op
}

/// `InputNumber`
fn input_number(game: &mut Game, decision: bool) {
    let answer = with_window(game, |message, game| {
        let input = &mut message.number_input;
        input.window.visible = true;
        decision.then(|| {
            let number = input.number();
            input.set_number(game, 0);
            input.window.active = false;
            (message.pending_message.num_input_variable, number)
        })
    });
    if let Some(Some((variable_id, number))) = answer {
        system::se_play_system(game, Sfx::Decision);
        game.variables.op(variable_id, Op::Set, number);
        game.map.set_need_refresh(true);
        interpreter::on_variable_changed(game, variable_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing;

    /// The lines of `tests/wordwrap.cpp`
    fn wrap(line: &str, limit: i32) -> Vec<String> {
        let font = font::Font::new(Some(1252), false);
        let mut lines = Vec::new();
        text_draw::word_wrap(&font, line, limit, |line| lines.push(line.to_owned()));
        lines
    }

    #[test]
    fn words_are_wrapped_as_in_the_original() {
        const LIMIT: i32 = 320 - 20;
        assert!(wrap("", LIMIT).is_empty());
        assert!(wrap("", 0).is_empty());
        assert_eq!(wrap("a", 0), ["a"]);
        for line in ["a", "Skeleton Attacks!", "Alex takes 300 damage!"] {
            assert_eq!(wrap(line, LIMIT), [line]);
        }
        let base = "Skeleton".repeat(6);
        let line = format!("{base}XYZ");
        assert_eq!(wrap(&line, LIMIT), [line.as_str()]);
        assert_eq!(wrap(&format!("{base} XYZ"), LIMIT), [base.as_str(), "XYZ"]);

        let full = "0123456789".repeat(5);
        for line in [full.clone(), format!("{full}X"), full.repeat(2)] {
            assert_eq!(wrap(&line, LIMIT), [line.as_str()]);
        }
        for space in [" ", "  "] {
            let lines = wrap(&format!("{full}{space}{full}"), LIMIT);
            assert_eq!(lines, [full.as_str(), &full]);
        }
        let short = &full[..full.len() - 1];
        assert_eq!(wrap(&format!("{short} {full}"), LIMIT), [short, &full]);
    }

    #[test]
    fn long_lines_of_a_wrapped_message_make_new_lines_and_pages() {
        let mut game = testing::game(Vec::new());
        create(&mut game);
        let word = "0123456789".repeat(4);
        let line = [word.as_str(); 5].join(" ");
        for (word_wrapped, expected) in [
            (false, format!("{line}\n\x0C")),
            (
                true,
                format!("{word}\n{word}\n{word}\n{word}\n\x0C{word}\n\x0C"),
            ),
        ] {
            let message = PendingMessage {
                texts: vec![line.clone()],
                word_wrapped,
                ..Default::default()
            };
            start_message_processing(&mut game, message);
            let window = game.message.window.as_ref().unwrap();
            assert_eq!(window.text.iter().collect::<String>(), expected);
        }
    }

    #[test]
    fn a_battle_has_its_own_window_at_the_top_in_2003() {
        for (ldb_id, position) in [(2000, 2), (2003, 0)] {
            let database = testing::database_of(ldb_id);
            let mut game = testing::game_with(database, testing::map_with(Vec::new()));
            create(&mut game);
            game.message.window.as_mut().unwrap().speed = 7;
            game.env.is_battle_running = true;
            create_in_battle(&mut game);
            assert_eq!(game.message.window.as_ref().unwrap().speed, 1);
            assert_eq!(real_position(&game), position);
            game.message.leave_battle();
            assert_eq!(game.message.window.as_ref().unwrap().speed, 7);
        }
    }
}
