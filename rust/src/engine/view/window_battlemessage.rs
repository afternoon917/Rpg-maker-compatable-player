//! What happens in a battle of 2000: `src/window_battlemessage.cpp`.

use super::window::Window;
use crate::engine::game::Game;

/// `linesPerPage`
pub const LINES_PER_PAGE: usize = 4;

pub struct WindowBattleMessage {
    pub window: Window,
    /// `GetLines`: one line of the window each
    pub lines: Vec<String>,
    /// The first line that is shown
    index: usize,
    needs_refresh: bool,
}

impl WindowBattleMessage {
    pub fn new(_game: &Game, _x: i32, _y: i32, _width: i32, _height: i32) -> Self {
        todo!("M5-2000: Window_BattleMessage")
    }

    /// Each line of the text, wrapped in the English engine
    pub fn push(&mut self, _game: &Game, _message: &str) {
        todo!("M5-2000: Push")
    }

    pub fn push_with_subject(&mut self, _game: &Game, _message: &str, _subject: &str) {
        todo!("M5-2000: PushWithSubject")
    }

    pub fn pop(&mut self) {
        todo!("M5-2000: Pop")
    }

    pub fn pop_until(&mut self, _line_number: usize) {
        todo!("M5-2000: PopUntil")
    }

    pub fn clear(&mut self) {
        todo!("M5-2000: Clear")
    }

    pub fn scroll_to_end(&mut self) {
        todo!("M5-2000: ScrollToEnd")
    }

    pub fn update(&mut self, _game: &Game) {
        todo!("M5-2000: Update")
    }

    pub fn is_page_filled(&self) -> bool {
        todo!("M5-2000: IsPageFilled")
    }
}
