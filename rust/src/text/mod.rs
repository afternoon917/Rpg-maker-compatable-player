//! Text encodings, normalisation of names, INI files and small text helpers.
//!
//! Texts are kept as `String`, so the helpers of the original that work on ASCII
//! or on single characters are those of the standard library: `Utils::LowerCase`
//! is `to_ascii_lowercase`, `StringIsAscii` is `is_ascii`, `DecodeUTF32` and
//! `UTF8Next` are `chars`. These two agree on valid text only; [`read_utf8`] treats
//! damaged text like `UTF8Next`, the one that draws texts.

#[allow(unused_variables)] // goes with the todo!() inside
pub mod detect;
mod encoding;
mod ini;
mod normalize;
mod strings;

pub use encoding::{Encoding, encoding_name};
pub use ini::Ini;
pub use normalize::normalize;
pub use strings::{read_line, read_utf8, replace_placeholders};
