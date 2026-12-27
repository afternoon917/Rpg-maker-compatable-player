//! Input of a number: `src/window_numberinput.cpp`. Only the debug menu shows the operator
//! before the number.

use super::font::system_color;
use super::game::Game;
use super::input::{Button, Input};
use super::text_draw::Align;
use super::view::list::priority;
use super::view::window::Window;
use crate::gfx::rect::Rect;

const DIGIT_BUTTONS: [Button; 10] = {
    use Button::*;
    [N0, N1, N2, N3, N4, N5, N6, N7, N8, N9]
};

/// Pixels from one digit to the next
const DIGIT_WIDTH: i32 = 12;

pub struct WindowNumberInput {
    /// Only its contents are visible. The keys go to it while it is active.
    pub window: Window,
    /// Stays when the window is closed without an answer.
    number: i64,
    digits_max: u32,
    /// The largest number that can be given to the window
    limit: i64,
    /// Digit under the cursor, 0 is the first one. With the operator 0 is the operator.
    index: u32,
    show_operator: bool,
    /// The sign; only the operator changes it.
    plus: bool,
}

impl WindowNumberInput {
    /// It has the size of the message and lies above it.
    pub fn new(game: &Game) -> Self {
        Self::new_at(game, 0, 0, 320, 80)
    }

    pub fn new_at(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut window = Window::new(game, x, y, width, height);
        window.create_full_contents();
        window.z = priority::WINDOW + 150;
        window.opacity = 0;
        window.active = false;
        let mut input = Self {
            window,
            number: 0,
            digits_max: 10,
            limit: 9_999_999_999,
            index: 9,
            show_operator: false,
            plus: true,
        };
        input.refresh(game);
        input.update_cursor();
        input
    }

    /// Writes the number into the window.
    fn refresh(&mut self, game: &Game) {
        self.window.clear_contents();
        // More digits than there is room for: those at the end are not visible, and those
        // before them are 0
        let width = self.digits_max.min(50) as usize;
        let sign = match (self.show_operator, self.plus) {
            (false, _) => "",
            (true, true) => "+",
            (true, false) => "-",
        };
        let number = format!("{sign}{:0width$}", self.number);
        let digits = number.get(..width + sign.len()).unwrap_or(&number);
        let left = if self.show_operator { 2 } else { 12 };
        for (index, _) in digits.char_indices() {
            let at = (index as i32 * DIGIT_WIDTH + left, 2);
            let digit = &digits[index..=index];
            (self.window).draw_text(game, at, system_color::DEFAULT, digit, Align::Left);
        }
    }

    fn update_cursor(&mut self) {
        let x = (self.index as i32).wrapping_mul(DIGIT_WIDTH);
        let left = if self.show_operator { -2 } else { 8 };
        self.window.cursor_rect = Rect::new(x.wrapping_add(left), 0, 14, 16);
    }

    /// `SetShowOperator`: a sign before the digits. It is drawn with the next change.
    pub fn set_show_operator(&mut self, show: bool) {
        self.show_operator = show;
    }

    /// Places of the cursor
    fn places(&self) -> u32 {
        self.digits_max + u32::from(self.show_operator)
    }

    /// `ResetIndex`
    fn reset_index(&mut self) {
        self.index = self.places() - 1;
    }

    /// Also puts the cursor on the last digit.
    pub fn set_max_digits(&mut self, game: &Game, digits: i32) {
        // The editor has up to 7; the original takes any number of digits
        self.digits_max = digits.max(1) as u32;
        // In 64 bits as the original computes it: for damaged data with more than 18 digits
        // it wraps, and can be -1
        self.limit = 10i64.wrapping_pow(digits.max(1) as u32).wrapping_sub(1);
        self.reset_index();
        self.update_cursor();
        self.refresh(game);
    }

    /// Also puts the cursor on the last digit.
    pub fn set_number(&mut self, game: &Game, number: i32) {
        self.plus = number >= 0;
        let number = i64::from(number.unsigned_abs());
        // Not `clamp`: the limit can be below 0
        self.number = if number > self.limit {
            self.limit
        } else {
            number
        };
        self.reset_index();
        self.update_cursor();
        self.refresh(game);
    }

    pub fn number(&self) -> i32 {
        let number = if self.plus {
            self.number
        } else {
            self.number.wrapping_neg().max(i64::from(i32::MIN))
        };
        // Below the smallest number only the low bits are left, as in the original
        number.min(i64::from(i32::MAX)) as i32
    }

    /// One frame. Returns how many changes there were, for
    /// [`play_cursor_moves`](super::system::play_cursor_moves).
    pub fn update(&mut self, game: &Game) -> i32 {
        self.window.update(game);
        match self.window.active {
            true => self.update_digits(game, &game.input),
            false => 0,
        }
    }

    fn update_digits(&mut self, game: &Game, input: &Input) -> i32 {
        let mut changes = 0;
        let (up, down) = (Button::Up, Button::Down);
        if input.is_repeated(up) || input.is_repeated(down) {
            if self.show_operator && self.index == 0 {
                self.plus = !self.plus;
            } else {
                let mut digit = self.digit();
                if input.is_repeated(up) {
                    digit = (digit + 1) % 10;
                }
                if input.is_repeated(down) {
                    digit = (digit + 9) % 10;
                }
                self.set_digit(digit);
            }
            if self.number == 0 {
                self.plus = true;
            }
            self.refresh(game);
            changes += 1;
        }
        if input.is_repeated(Button::Right) && self.digits_max >= 2 {
            self.index = (self.index + 1) % self.places();
            changes += 1;
        }
        if input.is_repeated(Button::Left) {
            self.index = (self.index + self.places() - 1) % self.places();
            changes += 1;
        }
        let pressed = (0..).zip(DIGIT_BUTTONS);
        let takes_digits = !self.show_operator || self.index > 0;
        let pressed = { pressed }.find(|(_, button)| input.is_triggered(*button));
        if let Some((digit, _)) = pressed.filter(|_| takes_digits) {
            self.set_digit(digit);
            self.index = (self.index + 1) % self.places();
            self.refresh(game);
            changes += 1;
        }
        self.update_cursor();
        changes
    }

    /// The value of the digit under the cursor. The original has it in 32 bits: with more
    /// than 10 digits it wraps, and from the 33rd digit on it is 0.
    fn place(&self) -> i64 {
        i64::from(10i32.wrapping_pow(self.places() - 1 - self.index))
    }

    fn digit(&self) -> i64 {
        // The original stops with a division by zero
        self.number.checked_div(self.place()).map_or(0, |n| n % 10)
    }

    fn set_digit(&mut self, digit: i64) {
        let change = (digit - self.digit()).wrapping_mul(self.place());
        self.number = self.number.wrapping_add(change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing;

    fn press(window: &mut WindowNumberInput, game: &Game, button: Button) -> i32 {
        let mut input = Input::default();
        input.update(&[button]);
        window.update_digits(game, &input);
        window.number()
    }

    #[test]
    fn digits_are_changed_one_by_one() {
        let game = testing::game(vec![]);
        let mut window = WindowNumberInput::new(&game);
        window.set_max_digits(&game, 3);
        let mut press = |button| press(&mut window, &game, button);
        assert_eq!(press(Button::Down), 9);
        assert_eq!(press(Button::Left), 9);
        assert_eq!(press(Button::Up), 19);
        assert_eq!(press(Button::N5), 59);
        assert_eq!(press(Button::Up), 50);
        assert_eq!(press(Button::Right), 50);
        assert_eq!(press(Button::N7), 750);
    }

    #[test]
    fn more_digits_than_fit_into_the_number() {
        let game = testing::game(vec![]);
        let mut window = WindowNumberInput::new(&game);
        // The first of 30 digits is worth what is left of 10^29 in 32 bits
        window.set_max_digits(&game, 30);
        press(&mut window, &game, Button::Right);
        let number = press(&mut window, &game, Button::Up);
        assert_eq!(number, 10i32.wrapping_pow(29));
        // And of the first of very many digits nothing is left, nor of the limit of the number
        window.set_max_digits(&game, i32::MAX);
        window.set_number(&game, 0);
        press(&mut window, &game, Button::Right);
        assert_eq!(press(&mut window, &game, Button::Up), -1);
    }
}
