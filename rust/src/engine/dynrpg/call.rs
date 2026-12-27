//! What a plugin gets when a comment calls it: `DynRpg::ParseArgs` and the others of
//! `src/game_dynrpg.h`.

use std::fmt;

use crate::engine::game::{Game, InterpreterId};
use crate::engine::interpreter::EventType;
use crate::engine::output;

/// Limit of this port for a text with its arguments, in bytes: it can name a long one again and
/// again.
const MAX_BYTES: usize = 1 << 25;

/// A function of a plugin that a comment calls. All arguments are texts, a plugin reads them
/// as what it wants with [`Call::args`] or with one of [`Call::int`], [`Call::float`] and
/// [`Call::text`]. If that fails the player sees a warning, and most functions do nothing:
///
/// ```ignore
/// let Some((id, x, y)) = call.args::<(&str, i32, i32)>(0) else {
///     return true;
/// };
/// ```
#[derive(Clone, Copy)]
pub struct Call<'a> {
    /// In lower case. Warnings begin with it.
    pub function: &'a str,
    pub args: &'a [String],
    /// `GetCurrentComment`: the comment as it is written
    pub comment: &'a str,
    pub interpreter: InterpreterId,
    /// `do_yield`: the event stops here for this frame.
    pub yields: bool,
}

impl<'a> Call<'a> {
    /// `ParseArgs`: as many arguments from `start` on as the tuple has. `None` and a warning if
    /// there are less of them or one is no number. More of them do not matter.
    pub fn args<T: Args<'a>>(&self, start: usize) -> Option<T> {
        let (args, is_valid) = self.args_or_default(start);
        is_valid.then_some(args)
    }

    /// Like [`Call::args`] for a function that does not ask whether that went well: the
    /// arguments up to the first wrong one, 0 or empty texts for the others.
    pub fn args_or_default<T: Args<'a>>(&self, start: usize) -> (T, bool) {
        let available = self.args.len().saturating_sub(start);
        if available < T::COUNT {
            output::warning(format_args!(
                "{}: Got {available} args (needs {} or more)",
                self.function,
                T::COUNT
            ));
            return Default::default();
        }
        let mut is_valid = true;
        let args = T::parse(self, start, &mut is_valid);
        (args, is_valid)
    }

    /// `ParseArg<int>`
    pub fn int(&self, index: usize) -> Option<i32> {
        self.arg(index)
    }

    /// `ParseArg<float>`
    pub fn float(&self, index: usize) -> Option<f32> {
        self.arg(index)
    }

    /// `ParseArg<std::string>`
    pub fn text(&self, index: usize) -> Option<&'a str> {
        self.arg(index)
    }

    fn arg<T: Arg<'a>>(&self, index: usize) -> Option<T> {
        let (value, is_valid) = self.arg_or_default(index);
        is_valid.then_some(value)
    }

    /// Like [`Call::args_or_default`], for one argument. Its warning for one that is missing
    /// is another one than that of `args`.
    pub fn arg_or_default<T: Arg<'a>>(&self, index: usize) -> (T, bool) {
        if index >= self.args.len() {
            output::warning(format_args!(
                "{}: Argument index {index} out of range",
                self.function
            ));
            return Default::default();
        }
        let mut is_valid = true;
        let value = self.parse(index, &mut is_valid);
        (value, is_valid)
    }

    /// `detail::parse_arg`. After a wrong argument no other one is read.
    fn parse<T: Arg<'a>>(&self, index: usize, is_valid: &mut bool) -> T {
        let Some(text) = self.args.get(index).filter(|_| *is_valid) else {
            return T::default();
        };
        match T::read(text) {
            Ok(value) => value,
            Err((value, expected)) => {
                output::warning(format_args!(
                    "{}: Arg {index} ({text}) is not {expected}",
                    self.function
                ));
                *is_valid = false;
                value
            }
        }
    }

    /// `args.subspan(count)`: a call without its first arguments. Its warnings count from the
    /// first one that is left. `yields` of the copy means nothing.
    pub fn skip(&self, count: usize) -> Call<'a> {
        Call {
            args: self.args.get(count..).unwrap_or_default(),
            ..*self
        }
    }

    /// `ParseVarArg`: the text of an argument with `$1` to `$9` replaced by the arguments
    /// behind it. `$$` is `$`. `None` and a warning if one of them is missing or if the text is too
    /// long.
    pub fn text_with_args(&self, index: usize) -> Option<String> {
        let warn = |message: fmt::Arguments| {
            output::warning(format_args!("{}: Vararg {message}", self.function));
        };
        let Some(text) = self.args.get(index) else {
            warn(format_args!("{index} out of range"));
            return None;
        };
        let mut result = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(at) = rest.find('$') {
            result.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            match rest.as_bytes().first() {
                Some(b'$') => {
                    result.push('$');
                    rest = &rest[1..];
                }
                Some(digit @ b'1'..=b'9') => {
                    let number = usize::from(digit - b'0');
                    let Some(arg) = self.args.get(index + number) else {
                        warn(format_args!("$-ref {number} out of range"));
                        return None;
                    };
                    if result.len() + arg.len() > MAX_BYTES {
                        warn(format_args!("{index} is too long"));
                        return None;
                    }
                    result.push_str(arg);
                    rest = &rest[1..];
                }
                _ => result.push('$'),
            }
        }
        result.push_str(rest);
        Some(result)
    }

    /// `Game_DynRpg::GetEventId`: `eventId` of DynRPG for the event that calls. The ID of a map
    /// event, that of a common event times -1, or 0 in a battle.
    pub fn event_id(&self, game: &Game) -> i32 {
        let Some(frame) = game.interpreter(self.interpreter).frame() else {
            return 0;
        };
        let frame = &frame.data;
        if frame.event_id > 0 {
            frame.event_id
        } else if frame.maniac_event_info >> 4 == EventType::CommonEvent as i32 {
            frame.maniac_event_id.wrapping_neg()
        } else {
            0
        }
    }
}

/// One argument: `i32`, `f32` or `&str`
pub trait Arg<'a>: Default {
    /// On a failure what the number is then, and what the warning says about it
    fn read(text: &'a str) -> Result<Self, (Self, &'static str)>;
}

impl<'a> Arg<'a> for i32 {
    fn read(text: &'a str) -> Result<Self, (Self, &'static str)> {
        read_int(text).map_err(|value| (value, "an integer"))
    }
}

impl<'a> Arg<'a> for f32 {
    fn read(text: &'a str) -> Result<Self, (Self, &'static str)> {
        read_float(text).map_err(|value| (value, "numeric"))
    }
}

impl<'a> Arg<'a> for &'a str {
    fn read(text: &'a str) -> Result<Self, (Self, &'static str)> {
        Ok(text)
    }
}

/// Several of them: a tuple with up to four
pub trait Args<'a>: Default {
    const COUNT: usize;
    fn parse(call: &Call<'a>, start: usize, is_valid: &mut bool) -> Self;
}

macro_rules! args {
    ($count:literal: $($arg:ident $offset:literal),+) => {
        impl<'a, $($arg: Arg<'a>),+> Args<'a> for ($($arg,)+) {
            const COUNT: usize = $count;
            fn parse(call: &Call<'a>, start: usize, is_valid: &mut bool) -> Self {
                ($(call.parse::<$arg>(start + $offset, is_valid),)+)
            }
        }
    };
}

args!(1: A 0);
args!(2: A 0, B 1);
args!(3: A 0, B 1, C 2);
args!(4: A 0, B 1, C 2, D 3);

/// `std::istringstream >> int`: the number at the start of a text. What is behind it does not
/// matter, so `0x10` is 0 and `4.7` is 4. An empty text is 0, as the original wants it. Fails with
/// the nearest number if it is too large, else with 0.
fn read_int(text: &str) -> Result<i32, i32> {
    if text.is_empty() {
        return Ok(0);
    }
    let (is_negative, digits) = split_sign(skip_space(text.as_bytes()));
    let digits = &digits[..count_digits(digits)];
    if digits.is_empty() {
        return Err(0);
    }
    let value = (digits.iter()).fold(0i64, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'))
    });
    let value = if is_negative { -value } else { value };
    i32::try_from(value).map_err(|_| if is_negative { i32::MIN } else { i32::MAX })
}

/// `std::istringstream >> float` of GCC, whose results are those of DynRPG: 1.5 for `1.5a`. The
/// library of the Android app fails for some letters behind a number, for `1.5a` too.
///
/// It takes everything that can belong to a number, so `1e` and `1e+` fail. `inf` and `nan` are
/// no numbers, `0x10` is 0. An empty text is 0. Fails with the largest number if it is too large,
/// else with 0.
fn read_float(text: &str) -> Result<f32, f32> {
    if text.is_empty() {
        return Ok(0.0);
    }
    let text = skip_space(text.as_bytes());
    let (_, digits) = split_sign(text);
    let mut end = text.len() - digits.len();
    let (mut has_digits, mut has_point, mut has_exponent) = (false, false, false);
    while let Some(byte) = text.get(end) {
        match byte {
            b'0'..=b'9' => has_digits = true,
            b'.' if !has_point && !has_exponent => has_point = true,
            b'e' | b'E' if has_digits && !has_exponent => {
                has_exponent = true;
                if let Some(b'+' | b'-') = text.get(end + 1) {
                    end += 1;
                }
            }
            _ => break,
        }
        end += 1;
    }
    let number = str::from_utf8(&text[..end]).ok();
    let number = number.and_then(|number| number.parse::<f32>().ok());
    match number {
        Some(value) if value.is_infinite() => Err(f32::MAX.copysign(value)),
        Some(value) => Ok(value),
        None => Err(0.0),
    }
}

fn skip_space(text: &[u8]) -> &[u8] {
    let is_space = |byte: &u8| matches!(byte, b' ' | b'\t'..=b'\r');
    let start = text.iter().position(|byte| !is_space(byte));
    &text[start.unwrap_or(text.len())..]
}

/// Whether there is a minus, and the text behind the sign
fn split_sign(text: &[u8]) -> (bool, &[u8]) {
    match text {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, text),
    }
}

fn count_digits(text: &[u8]) -> usize {
    let end = text.iter().position(|byte| !byte.is_ascii_digit());
    end.unwrap_or(text.len())
}

/// `StripImageExtension`: plugins name the whole file, the search for images wants it without
/// the extension.
pub fn strip_image_extension(file_name: &str) -> &str {
    for extension in [".bmp", ".png", ".xyz"] {
        let Some(at) = file_name.len().checked_sub(extension.len()) else {
            continue;
        };
        // A name that is only an extension stays
        if at > 0 && file_name.as_bytes()[at..].eq_ignore_ascii_case(extension.as_bytes()) {
            return &file_name[..at];
        }
    }
    file_name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_args<T>(args: &[&str], test: impl FnOnce(&Call) -> T) -> T {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        test(&Call {
            function: "func",
            args: &args,
            comment: "",
            interpreter: InterpreterId::Foreground,
            yields: false,
        })
    }

    /// "Arg parse" of `tests/dynrpg.cpp`
    #[test]
    fn arguments_are_read_as_what_is_wanted() {
        with_args(&["A", "1y", "2.5 x"], |call| {
            assert_eq!(call.args::<(&str, i32, f32)>(0), Some(("A", 1, 2.5)));
            assert_eq!(call.args::<(i32, i32, f32)>(0), None);
            assert_eq!(
                call.args_or_default::<(f32, i32, &str)>(0),
                ((0.0, 0, ""), false)
            );
            assert_eq!(call.args::<(&str, &str, i32)>(0), Some(("A", "1y", 2)));
            assert_eq!(call.args::<(i32, &str)>(1), Some((1, "2.5 x")));
            assert_eq!(call.args::<(i32, i32)>(2), None);
            assert_eq!(call.args::<(i32,)>(9), None);
            assert_eq!(call.skip(1).int(0), Some(1));
            assert_eq!(call.skip(9).text(0), None);
        });
        with_args(&["", ""], |call| {
            assert_eq!(call.args::<(f32, i32)>(0), Some((0.0, 0)));
        });
        // The ones up to the wrong one keep their value
        with_args(&["7", "99999999999", "3"], |call| {
            let args = call.args_or_default::<(i32, i32, i32)>(0);
            assert_eq!(args, ((7, i32::MAX, 0), false));
            assert_eq!(call.int(1), None);
            assert_eq!(call.arg_or_default(1), (i32::MAX, false));
        });
    }

    #[test]
    fn text_with_references_to_arguments() {
        let read = |args: &[&str]| with_args(args, |call| call.text_with_args(0));
        assert_eq!(read(&["a$1$$1b$2$", "가", "x"]).unwrap(), "a가$1bx$");
        assert_eq!(read(&["$0 $x $가 $"]).unwrap(), "$0 $x $가 $");
        assert_eq!(read(&["$3", "1", "2"]), None);
        assert_eq!(read(&[]), None);
        // The original would take all memory
        let long = "a".repeat(MAX_BYTES / 2);
        assert_eq!(read(&["$1$1", &long]).unwrap().len(), MAX_BYTES);
        assert_eq!(read(&["$1$1$1", &long]), None);
    }

    #[test]
    fn extensions_of_images() {
        for (name, expected) in [
            ("Picture\\a.PNG", "Picture\\a"),
            ("a.bmp.xyz", "a.bmp"),
            (".png", ".png"),
            ("가.png", "가"),
            ("png", "png"),
            ("a.jpg", "a.jpg"),
        ] {
            assert_eq!(strip_image_extension(name), expected);
        }
    }

    /// The expected values are those of `std::istringstream` with the library of GCC 13.
    #[test]
    fn numbers_as_streams_read_them() {
        const MAX: f32 = f32::MAX;
        #[rustfmt::skip]
        let cases = [
            ("", Ok(0), Ok(0.0)),
            (" \t\r\n12 3", Ok(12), Ok(12.0)),
            ("  ", Err(0), Err(0.0)),
            ("+5", Ok(5), Ok(5.0)),
            ("-5.75x", Ok(-5), Ok(-5.75)),
            ("- 5", Err(0), Err(0.0)),
            ("+-5", Err(0), Err(0.0)),
            ("007", Ok(7), Ok(7.0)),
            ("0x10", Ok(0), Ok(0.0)),
            ("1.5a", Ok(1), Ok(1.5)),
            ("1.5.5", Ok(1), Ok(1.5)),
            (".5", Err(0), Ok(0.5)),
            ("5.", Ok(5), Ok(5.0)),
            (".", Err(0), Err(0.0)),
            ("1e", Ok(1), Err(0.0)),
            ("1e+", Ok(1), Err(0.0)),
            ("1E+2.5", Ok(1), Ok(100.0)),
            ("1e2e3", Ok(1), Ok(100.0)),
            ("e5", Err(0), Err(0.0)),
            (".e5", Err(0), Err(0.0)),
            ("inf", Err(0), Err(0.0)),
            ("nan", Err(0), Err(0.0)),
            ("1e99", Ok(1), Err(MAX)),
            ("-1e99", Ok(-1), Err(-MAX)),
            ("1e-99", Ok(1), Ok(0.0)),
            ("2147483647", Ok(i32::MAX), Ok(2147483648.0)),
            ("2147483648", Err(i32::MAX), Ok(2147483648.0)),
            ("-2147483648", Ok(i32::MIN), Ok(-2147483648.0)),
            ("-99999999999999999999", Err(i32::MIN), Ok(-1e20)),
            ("가", Err(0), Err(0.0)),
        ];
        for (text, int, float) in cases {
            assert_eq!(read_int(text), int, "{text}");
            assert_eq!(read_float(text), float, "{text}");
        }
    }
}
