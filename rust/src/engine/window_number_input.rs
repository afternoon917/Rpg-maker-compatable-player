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
        // The editor has up to 7; the original has no limit that works
        self.digits_max = digits.clamp(1, 18) as u32;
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
        i32::try_from(self.number).unwrap_or(i32::MAX)
    }

    /// One frame. True if something changed, then the caller plays the sound of the cursor.
    pub fn update(&mut self, input: &Input) -> bool {
        if !self.active {
            return false;
        }
        let mut changed = false;
        let (up, down) = (Button::Up, Button::Down);
        if input.is_repeated(up) || input.is_repeated(down) {
            let step = i64::from(input.is_repeated(up)) + 9 * i64::from(input.is_repeated(down));
            self.set_digit((self.digit() + step) % 10);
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

    fn place(&self) -> i64 {
        10i64.pow(self.digits_max - 1 - self.index)
    }

    fn digit(&self) -> i64 {
        self.number / self.place() % 10
    }

    fn set_digit(&mut self, digit: i64) {
        self.number += (digit - self.digit()) * self.place();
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
}
