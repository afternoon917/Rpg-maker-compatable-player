//! Replay of a recorded game: `LogSource` of `src/input_source.cpp`.

use super::input::{BUTTON_COUNT, Button};
use super::output;
use crate::text::read_line;

/// The lines `F <frame>[,<button>...]` of a log. Each holds for one update.
pub struct LogSource {
    log: Vec<u8>,
    /// Where the next line starts
    position: usize,
    /// False for the old format without a header: a line of 0 and 1 for each update
    has_header: bool,
    /// Line that waits for its frame
    next: Option<(i32, Vec<Button>)>,
    pressed: Vec<Button>,
    end: End,
}

/// The flags of the stream in the original: the end is only noticed by the read after the one
/// that came to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    No,
    Reached,
    Failed,
}

impl LogSource {
    /// `Err` has the text of the `Output::Error` of the original.
    pub fn new(log: Vec<u8>) -> Result<Self, String> {
        let mut source = Self {
            log,
            position: 0,
            has_header: false,
            next: None,
            pressed: Vec::new(),
            end: End::No,
        };
        let header = source.line();
        if header.starts_with("H EasyRPG") {
            let version = source.line();
            if !version.starts_with("V 2") {
                return Err(format!("Unsupported logfile version {version}"));
            }
            source.has_header = true;
        } else {
            output::debug(format_args!("Using legacy inputlog format"));
        }
        Ok(source)
    }

    /// `ReadLine`. Empty at the end
    fn line(&mut self) -> String {
        if self.end != End::No {
            self.end = End::Failed;
            return String::new();
        }
        let mut rest = &self.log[self.position..];
        let line = read_line(&mut rest).map(|line| String::from_utf8_lossy(line).into_owned());
        self.position = self.log.len() - rest.len();
        if line.is_none() {
            self.end = End::Reached;
        }
        line.unwrap_or_default()
    }

    /// The buttons for this update. `frame_counter` is that of the game, `None` before there
    /// is one: then the log waits.
    pub fn update(&mut self, frame_counter: Option<i32>) -> &[Button] {
        if !self.has_header {
            self.read_bits();
            return &self.pressed;
        }
        let Some(frame_counter) = frame_counter else {
            return &self.pressed;
        };
        if self.next.is_none() {
            self.pressed.clear();
            self.next = self.next_frame();
        }
        let next = self.next.take_if(|(frame, _)| *frame == frame_counter);
        if let Some((_, buttons)) = next {
            self.pressed = buttons;
        }
        &self.pressed
    }

    fn next_frame(&mut self) -> Option<(i32, Vec<Button>)> {
        if self.end != End::No {
            self.end = End::Failed;
        }
        while self.end == End::No {
            let line = self.line();
            let Some(keys) = line.strip_prefix("F ") else {
                continue;
            };
            let number = keys.split(',').next().unwrap_or_default();
            let buttons = keys.split(',').filter_map(|key| {
                let index = Button::NAMES.iter().position(|name| *name == key)?;
                Some(Button::ALL[index])
            });
            // -1 stands for "no line" in the original
            return Some((leading_number(number), buttons.collect())).filter(|line| line.0 != -1);
        }
        None
    }

    /// The old format is the output of `std::bitset`, the last button first.
    fn read_bits(&mut self) {
        let rest = &self.log[self.position..];
        let blank = rest.iter().take_while(|byte| byte.is_ascii_whitespace());
        let start = self.position + blank.count();
        let digits = self.log[start..].iter().take(BUTTON_COUNT);
        let count = digits
            .take_while(|byte| matches!(byte, b'0' | b'1'))
            .count();
        self.position = start + count;
        if count == 0 {
            self.end = End::Failed;
            return;
        }
        let bits = self.log[start..self.position].iter().rev();
        let pressed = bits.zip(Button::ALL).filter(|(bit, _)| **bit == b'1');
        self.pressed = pressed.map(|(_, button)| button).collect();
    }

    /// The program ends in the next frame.
    pub fn is_over(&self) -> bool {
        self.end == End::Failed
    }
}

/// `atoi`
fn leading_number(text: &str) -> i32 {
    let text = text.trim_start();
    let sign = usize::from(text.starts_with(['-', '+']));
    let digits = text[sign..].bytes().take_while(u8::is_ascii_digit).count();
    text[..sign + digits].parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_holds_for_its_frame() {
        let log =
            "H EasyRPG Player Recording\nV 2 0.8\nD today\nF 2,UP,X\nF 3,UP,SHIFT\nF 1,DOWN\n";
        let mut source = LogSource::new(log.into()).unwrap();
        assert_eq!(source.update(None), []);
        assert_eq!(source.update(Some(1)), []);
        assert_eq!(source.update(Some(2)), [Button::Up]);
        // The frame counter stands still while the screen changes
        assert_eq!(source.update(Some(2)), []);
        assert_eq!(source.update(Some(3)), [Button::Up, Button::Shift]);
        // A frame that is over never comes
        assert_eq!(source.update(Some(4)), []);
        assert!(!source.is_over());
        assert_eq!(source.update(Some(1)), [Button::Down]);
        assert_eq!(source.update(Some(5)), []);
        assert!(
            !source.is_over(),
            "the end is only noticed one update later"
        );
        source.update(Some(6));
        assert!(source.is_over());
    }

    #[test]
    fn other_headers() {
        let error = LogSource::new(b"H EasyRPG\nV 3\n".to_vec()).err();
        assert_eq!(error.as_deref(), Some("Unsupported logfile version V 3"));
        let mut source = LogSource::new(b"old\n0100001\n1 2".to_vec()).unwrap();
        assert_eq!(source.update(None), [Button::Up, Button::Cancel]);
        assert_eq!(source.update(None), [Button::Up]);
        source.update(None);
        assert!(source.is_over());
    }

    #[test]
    fn numbers() {
        assert_eq!(leading_number(" 12x"), 12);
        assert_eq!(leading_number("-3"), -3);
        assert_eq!(leading_number("x"), 0);
    }
}
