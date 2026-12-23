//! The message window: `src/window_message.cpp`. Its state decides how long a message takes,
//! so all of it is here. M3 adds what only the drawing needs: colors, faces, positions and
//! the window with the gold.
//!
//! While a function here runs, the window is taken out of the game and gets `&Game`.

use super::async_op::AsyncOp;
use super::font;
use super::game::Game;
use super::input::Button;
use super::interpreter::{self, commands_message};
use super::message::parse_param;
use super::pending_message::PendingMessage;
use super::system::{self, Sfx};
use super::variables::Op;
use super::window_number_input::WindowNumberInput;
use super::window_selectable::Selectable;

/// `message_animation_frames`: opening and closing
const ANIMATION_FRAMES: i32 = 7;
const LINES_PER_PAGE: i32 = 4;

/// Other modules ask the functions of `message`.
pub struct WindowMessage {
    pub(super) pending_message: PendingMessage,
    pub(super) visible: bool,
    pub(super) closing: bool,
    /// Frames until the window is open or closed
    animation_frames: i32,
    /// The message ended in this frame. A foreground event can show the next one already.
    close_started_this_frame: bool,
    close_finished_this_frame: bool,
    pub(super) number_input: WindowNumberInput,
    /// Its index is -1 while there is nothing to choose.
    choices: Selectable,
    /// Lines end with `\n` and pages with `\f`.
    text: Vec<char>,
    /// Next character of `text`
    text_index: usize,
    /// Frames until the text goes on
    wait_count: i32,
    /// Waits for a button, at the end of a page or at `\!`.
    pause: bool,
    /// `\s[]`, from 1 to 20: slower with higher numbers
    speed: i32,
    /// `\>`, up to the end of the line
    instant_speed: bool,
    /// `\^`: the page ends without a button.
    kill_page: bool,
    line_char_counter: i32,
    prev_char_printable: bool,
    prev_char_waited: bool,
    /// The font of the page, which stays when the system graphic changes meanwhile
    page_font: font::Font,
}

impl Default for WindowMessage {
    fn default() -> Self {
        let mut choices = Selectable::new(0, LINES_PER_PAGE);
        choices.set_index(-1);
        Self {
            pending_message: PendingMessage::default(),
            visible: false,
            closing: false,
            animation_frames: 0,
            close_started_this_frame: false,
            close_finished_this_frame: false,
            number_input: WindowNumberInput::default(),
            choices,
            text: Vec::new(),
            text_index: 0,
            wait_count: 0,
            pause: false,
            speed: 1,
            instant_speed: false,
            kill_page: false,
            line_char_counter: 0,
            prev_char_printable: false,
            prev_char_waited: true,
            page_font: font::Font::default(),
        }
    }
}

/// One unit of the text (`Utils::TextNext`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Char(char),
    /// The letter of a command after the escape character
    Command(char),
    /// `$A`: a symbol of the extra font
    Exfont,
}

impl WindowMessage {
    /// `IsMessagePending`
    pub fn is_message_pending(&self) -> bool {
        self.visible && !self.closing
    }

    /// `GetAllowNextMessage`
    pub fn allows_next_message(&self, foreground: bool) -> bool {
        let is_active = self.visible || self.close_finished_this_frame;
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
        // Long lines are only wrapped in battles: M5
        let mut lines = 0;
        for line in &self.pending_message.texts {
            let without_end = line.strip_suffix('\x0C');
            self.text.extend(without_end.unwrap_or(line).chars());
            self.text.push('\n');
            lines += 1;
            if lines == LINES_PER_PAGE || without_end.is_some() {
                self.text.push('\x0C');
                lines = 0;
            }
        }
        if self.text.last() != Some(&'\x0C') {
            self.text.push('\x0C');
        }
        let choices = self.pending_message.choice_count() as i32;
        self.choices.item_max = choices.min(LINES_PER_PAGE);

        self.closing = false;
        self.animation_frames = if self.visible || game.is_battle_running() {
            0
        } else {
            ANIMATION_FRAMES
        };
        self.visible = true;
        self.insert_new_page(game);
    }

    fn insert_new_page(&mut self, game: &Game) {
        self.choices.set_index(-1);
        self.pause = false;
        self.number_input.active = false;
        self.number_input.visible = false;
        self.kill_page = false;
        self.speed = 1;
        self.instant_speed = false;
        self.prev_char_printable = false;
        self.prev_char_waited = true;
        self.page_font = font::Font::current(&game.env, &game.system.data);
        if self.pending_message.num_input_digits > 0 && self.pending_message.texts.is_empty() {
            self.start_number_input(game);
        }
        self.line_char_counter = 0;
    }

    fn on_finish_page(&mut self, game: &Game) {
        if self.pending_message.choice_count() > 0 {
            self.choices.set_index(0);
        } else if self.pending_message.num_input_digits > 0 {
            self.start_number_input(game);
        } else if !self.kill_page {
            let fast_forward = Button::DebugMessageFastForward;
            self.pause = !(can_fast_forward(game) && game.input.is_pressed(fast_forward));
        }
        self.kill_page = false;
        self.line_char_counter = 0;
    }

    fn start_number_input(&mut self, game: &Game) {
        let window = &mut self.number_input;
        window.set_max_digits(self.pending_message.num_input_digits);
        if game.env.is_patch_dynrpg() {
            let value = game.variables.get(self.pending_message.num_input_variable);
            window.set_number(value.max(0));
        }
        window.active = true;
        window.visible |= self.visible && self.animation_frames == 0;
        window.update(&game.input);
    }

    /// `FinishMessageProcessing`
    fn finish(&mut self, game: &Game) {
        self.text.clear();
        self.text_index = 0;
        self.pause = false;
        self.kill_page = false;
        self.line_char_counter = 0;
        self.choices.set_index(-1);
        self.pending_message = PendingMessage::default();
        if self.number_input.visible {
            self.number_input.active = false;
            self.number_input.visible = false;
        }
        if game.is_battle_running() {
            self.visible = false;
        } else {
            self.closing = true;
            self.animation_frames = ANIMATION_FRAMES;
        }
        self.close_started_this_frame = true;
        // As in RPG_RT, which does this at the end of a frame
        self.update_animation();
    }

    /// `Window::Update`
    fn update_animation(&mut self) {
        if self.animation_frames > 0 {
            self.animation_frames -= 1;
            if self.closing && self.animation_frames == 0 {
                self.visible = false;
                self.closing = false;
            }
        }
    }

    /// The token at `text_index`, with the place after it. `None` at the end.
    fn next_token(&self, game: &Game) -> Option<(Token, usize)> {
        let at = self.text_index;
        let character = *self.text.get(at)?;
        let next = self.text.get(at + 1).copied();
        Some(match next {
            // M6 adds `$[1,2]` of the Maniac patch
            Some('a'..='z' | 'A'..='Z') if character == '$' => (Token::Exfont, at + 2),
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

        loop {
            if self.wait_count > 0 {
                self.wait_count -= 1;
                return false;
            }
            if self.pause || self.choices.index >= 0 || self.number_input.active {
                return false;
            }
            let Some((token, next)) = self.next_token(game) else {
                return true;
            };
            let start = std::mem::replace(&mut self.text_index, next);
            match token {
                Token::Exfont => {
                    if !self.show_character(font::EXFONT_WIDTH) {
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
                Token::Char(character) => {
                    if !self.show_character(self.page_font.width(character.into())) {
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

    fn end_line(&mut self, game: &Game) {
        let end_page = self.text.get(self.text_index) == Some(&'\x0C');
        let mut wait_frames = 0;
        if self.instant_speed {
            // RPG_RT always waits here at the end of a page.
            wait_frames = if end_page { 2 } else { 0 };
        } else if !self.prev_char_printable {
            wait_frames = 1 + i32::from(end_page);
        }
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
                (_, self.text_index) = parse_param(game, &self.text, self.text_index, 'C');
                self.wait_for_non_printable(0);
            }
            's' | 'S' => {
                let speed;
                (speed, self.text_index) = parse_param(game, &self.text, self.text_index, 'S');
                self.wait_for_non_printable(0);
                self.speed = speed.clamp(1, 20);
            }
            // Half of a space
            '_' => self.wait_for_character(1),
            '!' => {
                self.wait_for_non_printable(0);
                self.pause = true;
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
            // `$` shows the gold, others nothing.
            _ => self.wait_for_non_printable(self.speed),
        }
    }

    /// `DrawGlyph`. False if the character has to wait for a frame first.
    fn show_character(&mut self, pixels: i32) -> bool {
        let width = (pixels + 5) / 6;
        if width >= 2 && self.prev_char_printable && !self.prev_char_waited {
            self.prev_char_waited = true;
            self.line_char_counter += 1;
            self.wait_count = 1;
            return false;
        }
        self.wait_for_character(width);
        true
    }

    /// `SetWaitForCharacter`: `width` is 1 for narrow characters, 2 for wide ones.
    fn wait_for_character(&mut self, width: i32) {
        let mut frames = 0;
        if !self.instant_speed && width > 0 {
            let rest = &self.text[self.text_index..];
            if rest.len() <= 1 || rest.starts_with(&['\n', '\x0C']) {
                frames = 2;
            } else if self.speed > 1 {
                frames = self.speed * width / 2 + 1;
            } else {
                // Every second narrow character waits, and the last one of a line.
                let waits = self.line_char_counter & 1 != 0 || rest[0] == '\n';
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

/// For the debug mode. M6 adds the switch of the Maniac patch.
fn can_fast_forward(game: &Game) -> bool {
    game.env.debug_flag
}

/// The constructor, in every new map scene. Clears the face.
pub fn create(game: &mut Game) {
    system::clear_message_face(game);
    game.message.window = Some(WindowMessage::default());
}

/// Calls a method of the window with the rest of the game.
fn with_window<T>(
    game: &mut Game,
    method: impl FnOnce(&mut WindowMessage, &Game) -> T,
) -> Option<T> {
    let mut window = game.message.window.take()?;
    let result = method(&mut window, game);
    game.message.window = Some(window);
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
    let window = game.message.window.as_mut()?;
    window.close_started_this_frame = false;
    window.close_finished_this_frame = false;
    let was_closing = window.closing;
    window.update_animation();
    window.close_finished_this_frame = was_closing && !window.closing;
    let moved = window.choices.update(&game.input) | window.number_input.update(&game.input);
    let is_open = window.visible && window.animation_frames == 0;
    if moved {
        system::se_play_system(game, Sfx::Cursor);
    }
    if !is_open {
        return None;
    }

    let window = game.message.window.as_mut()?;
    if window.wait_count > 0 {
        window.wait_count -= 1;
        return None;
    }
    // M6 adds the mouse button of the Maniac patch
    let decision = game.input.is_triggered(Button::Decision);
    let cancel = game.input.is_triggered(Button::Cancel);
    if window.pause {
        if !decision && !cancel {
            return None;
        }
        window.pause = false;
    }
    let mut op = None;
    if window.choices.index >= 0 {
        op = input_choice(game, decision, cancel);
        if game.message.window.as_ref()?.choices.index >= 0 {
            return op;
        }
    }
    if game.message.window.as_ref()?.number_input.active {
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
    let Some(window) = &mut game.message.window else {
        return;
    };
    window.number_input.visible = true;
    if !decision {
        return;
    }
    let variable_id = window.pending_message.num_input_variable;
    let number = window.number_input.number();
    window.number_input.set_number(0);
    window.number_input.active = false;
    system::se_play_system(game, Sfx::Decision);
    game.variables.op(variable_id, Op::Set, number);
    game.map.set_need_refresh(true);
    interpreter::on_variable_changed(game, variable_id);
}
