//! Input of a number: `src/window_numberinput.cpp`. Without the operator before the number,
//! which only the debug menu shows.

use super::input::{Button, Input};

const DIGIT_BUTTONS: [Button; 10] = {
    use Button::*;
    [N0, N1, N2, N3, N4, N5, N6, N7, N8, N9]
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowNumberInput {
    /// Stays when the window is closed without an answer.
    number: i64,
    digits_max: u32,
    /// The largest number that can be given to the window
    limit: i64,
    /// Digit under the cursor, 0 is the first one
    index: u32,
    /// The keys go to this window.
    pub active: bool,
    pub visible: bool,
}

impl Default for WindowNumberInput {
    fn default() -> Self {
        Self {
            number: 0,
            digits_max: 10,
            limit: 9_999_999_999,
            index: 9,
            active: false,
            visible: false,
        }
    }
}

impl WindowNumberInput {
    /// Also puts the cursor on the last digit.
    pub fn set_max_digits(&mut self, digits: i32) {
        // The editor has up to 7; the original takes any number of digits
        self.digits_max = digits.max(1) as u32;
        // In 64 bits as the original computes it: for damaged data with more than 18 digits
        // it wraps, and can be -1
        self.limit = 10i64.wrapping_pow(digits.max(1) as u32).wrapping_sub(1);
        self.index = self.digits_max - 1;
    }

    /// Also puts the cursor on the last digit.
    pub fn set_number(&mut self, number: i32) {
        let number = i64::from(number.unsigned_abs());
        // Not `clamp`: the limit can be below 0
        self.number = if number > self.limit {
            self.limit
        } else {
            number
        };
        self.index = self.digits_max - 1;
    }

    pub fn number(&self) -> i32 {
        // Below the smallest number only the low bits are left, as in the original
        self.number.min(i64::from(i32::MAX)) as i32
    }

    /// One frame. True if something changed, then the caller plays the sound of the cursor.
    pub fn update(&mut self, input: &Input) -> bool {
        if !self.active {
            return false;
        }
        let mut changed = false;
        let (up, down) = (Button::Up, Button::Down);
        if input.is_repeated(up) || input.is_repeated(down) {
            let mut digit = self.digit();
            if input.is_repeated(up) {
                digit = (digit + 1) % 10;
            }
            if input.is_repeated(down) {
                digit = (digit + 9) % 10;
            }
            self.set_digit(digit);
            changed = true;
        }
        if input.is_repeated(Button::Right) && self.digits_max >= 2 {
            self.index = (self.index + 1) % self.digits_max;
            changed = true;
        }
        if input.is_repeated(Button::Left) {
            self.index = (self.index + self.digits_max - 1) % self.digits_max;
            changed = true;
        }
        let pressed = (0..).zip(DIGIT_BUTTONS);
        if let Some((digit, _)) = { pressed }.find(|(_, button)| input.is_triggered(*button)) {
            self.set_digit(digit);
            self.index = (self.index + 1) % self.digits_max;
            changed = true;
        }
        changed
    }

    /// The value of the digit under the cursor. The original has it in 32 bits: with more
    /// than 10 digits it wraps, and from the 33rd digit on it is 0.
    fn place(&self) -> i64 {
        i64::from(10i32.wrapping_pow(self.digits_max - 1 - self.index))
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

    #[test]
    fn digits_are_changed_one_by_one() {
        let mut window = WindowNumberInput {
            active: true,
            ..Default::default()
        };
        window.set_max_digits(3);
        let mut press = |button| {
            let mut input = Input::default();
            input.update(&[button]);
            window.update(&input);
            window.number()
        };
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
        let mut window = WindowNumberInput {
            active: true,
            ..Default::default()
        };
        let press = |window: &mut WindowNumberInput, button| {
            let mut input = Input::default();
            input.update(&[button]);
            window.update(&input);
            window.number()
        };
        // The first of 30 digits is worth what is left of 10^29 in 32 bits
        window.set_max_digits(30);
        press(&mut window, Button::Right);
        assert_eq!(press(&mut window, Button::Up), 10i32.wrapping_pow(29));
        // And of the first of very many digits nothing is left, nor of the limit of the number
        window.set_max_digits(i32::MAX);
        window.set_number(0);
        press(&mut window, Button::Right);
        assert_eq!(press(&mut window, Button::Up), -1);
    }
}
