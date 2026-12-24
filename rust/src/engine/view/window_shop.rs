//! What a shop says, and its commands: `src/window_shop.cpp`.

use super::window::Window;
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::scene_shop::Mode;
use crate::engine::system::{self, Sfx};
use crate::engine::text_draw::Align;
use crate::gfx::rect::Rect;

/// Pixels that a face takes from a line: left margin, face and right margin
const FACE_SPACE: i32 = 8 + 48 + 16;

/// The lines of the commands; line 0 is the greeting
const BUY_LINE: i32 = 1;
const SELL_LINE: i32 = 2;
const LEAVE_LINE: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Buy,
    Sell,
    Leave,
}

pub struct WindowShop {
    pub window: Window,
    /// 0 to 2: which texts of the database
    shop_type: i32,
    mode: Mode,
    /// The line under the cursor
    index: i32,
    /// The command that was chosen last
    pub choice: Choice,
}

/// The texts of a `shop_type`: greeting and second greeting, the three commands, and what is
/// said while buying and selling. Empty ones for a number that the editor does not know.
fn texts(game: &Game, shop_type: i32) -> [&str; 11] {
    let t = &game.env.db.terms;
    match shop_type {
        0 => [
            &t.shop_greeting1,
            &t.shop_regreeting1,
            &t.shop_buy1,
            &t.shop_sell1,
            &t.shop_leave1,
            &t.shop_buy_select1,
            &t.shop_buy_number1,
            &t.shop_purchased1,
            &t.shop_sell_select1,
            &t.shop_sell_number1,
            &t.shop_sold1,
        ],
        1 => [
            &t.shop_greeting2,
            &t.shop_regreeting2,
            &t.shop_buy2,
            &t.shop_sell2,
            &t.shop_leave2,
            &t.shop_buy_select2,
            &t.shop_buy_number2,
            &t.shop_purchased2,
            &t.shop_sell_select2,
            &t.shop_sell_number2,
            &t.shop_sold2,
        ],
        2 => [
            &t.shop_greeting3,
            &t.shop_regreeting3,
            &t.shop_buy3,
            &t.shop_sell3,
            &t.shop_leave3,
            &t.shop_buy_select3,
            &t.shop_buy_number3,
            &t.shop_purchased3,
            &t.shop_sell_select3,
            &t.shop_sell_number3,
            &t.shop_sold3,
        ],
        _ => [""; 11],
    }
}

impl WindowShop {
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32, shop_type: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        let mut this = Self {
            window,
            shop_type,
            mode: Mode::BuySellLeave,
            index: BUY_LINE,
            choice: Choice::Buy,
        };
        this.refresh(game);
        this
    }

    pub fn set_mode(&mut self, game: &Game, mode: Mode) {
        self.mode = mode;
        self.refresh(game);
    }

    pub fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        let data = &game.system.data;
        let mut x = 0;
        if !data.face_name.is_empty() {
            let face_x = if data.face_right {
                248
            } else {
                x += FACE_SPACE;
                8
            };
            let at = (face_x, 8);
            (self.window).draw_face(game, &data.face_name, data.face_id, at, data.face_flip);
        }
        let [
            greeting,
            regreeting,
            buy,
            sell,
            leave,
            buy_select,
            buy_number,
            purchased,
            sell_select,
            sell_number,
            sold,
        ] = texts(game, self.shop_type);
        let text = match self.mode {
            Mode::BuySellLeave => greeting,
            Mode::BuySellLeave2 => regreeting,
            Mode::Buy => buy_select,
            Mode::BuyHowMany => buy_number,
            Mode::Bought => purchased,
            Mode::Sell => sell_select,
            Mode::SellHowMany => sell_number,
            Mode::Sold => sold,
        };
        let color = system_color::DEFAULT;
        (self.window).draw_text(game, (x, 2), color, text, Align::Left);
        if self.has_commands() {
            for (line, command) in [(BUY_LINE, buy), (SELL_LINE, sell), (LEAVE_LINE, leave)] {
                let at = (x + 12, 2 + line * 16);
                (self.window).draw_text(game, at, color, command, Align::Left);
            }
        }
        self.update_cursor(game);
    }

    fn has_commands(&self) -> bool {
        matches!(self.mode, Mode::BuySellLeave | Mode::BuySellLeave2)
    }

    /// `UpdateCursorRect`
    fn update_cursor(&mut self, game: &Game) {
        let data = &game.system.data;
        let mut x = 4;
        let mut width = self.window.contents_size().0 - 8;
        if !data.face_name.is_empty() {
            if !data.face_right {
                x += FACE_SPACE;
            }
            width -= FACE_SPACE;
        }
        self.window.cursor_rect = match self.has_commands() {
            true => Rect::new(x, self.index * 16, width, 16),
            false => Rect::default(),
        };
    }

    pub fn update(&mut self, game: &mut Game) {
        self.window.update(game);
        if self.window.active && self.has_commands() {
            let input = &game.input;
            let down = input.is_repeated(Button::Down) || input.is_triggered(Button::ScrollDown);
            let up = input.is_repeated(Button::Up) || input.is_triggered(Button::ScrollUp);
            if down {
                self.index = if self.index < LEAVE_LINE {
                    self.index + 1
                } else {
                    BUY_LINE
                };
                system::se_play_system(game, Sfx::Cursor);
            }
            if up {
                self.index = if self.index > BUY_LINE {
                    self.index - 1
                } else {
                    LEAVE_LINE
                };
                system::se_play_system(game, Sfx::Cursor);
            }
            if game.input.is_triggered(Button::Decision) {
                system::se_play_system(game, Sfx::Decision);
                self.choice = match self.index {
                    BUY_LINE => Choice::Buy,
                    SELL_LINE => Choice::Sell,
                    _ => Choice::Leave,
                };
            }
        }
        self.update_cursor(game);
    }
}
