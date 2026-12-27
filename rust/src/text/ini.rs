use std::collections::{HashMap, HashSet};

use super::encoding::{Encoding, encoding_name};
use super::strings::{atoi, is_space, read_line, trim};

/// A line is cut after this many bytes, the names of sections and of values that go
/// on in the next line after `MAX_NAME`: the buffers of inih without their final NUL.
const MAX_LINE: usize = 199;
const MAX_NAME: usize = 49;

/// Values of an INI file. They are bytes, because the encoding is that of the game.
#[derive(Debug, Default)]
pub struct Ini {
    /// The keys are `section=name` in lower case.
    values: HashMap<Vec<u8>, Vec<u8>>,
    sections: HashSet<Vec<u8>>,
    error_line: usize,
}

impl Ini {
    /// Reads the file. Lines with errors are skipped.
    pub fn parse(data: &[u8]) -> Self {
        Self::parse_lines(data, MAX_LINE)
    }

    /// Like [`Ini::parse`], but no line is too long. For the settings of the player: the address of
    /// a file in a folder of the phone is easily longer than `MAX_LINE`.
    pub fn parse_long_lines(data: &[u8]) -> Self {
        Self::parse_lines(data, usize::MAX)
    }

    fn parse_lines(mut data: &[u8], max_line: usize) -> Self {
        let mut ini = Self::default();
        let mut section: &[u8] = b"";
        // Name of the last value: an indented line adds a line to it
        let mut last_name: &[u8] = b"";
        let mut number = 0;
        while let Some(line) = read_line(&mut data) {
            number += 1;
            let line = until(line, |byte| byte == 0);
            let line = &line[..line.len().min(max_line)];
            let text = match line.strip_prefix(b"\xef\xbb\xbf") {
                Some(text) if number == 1 => text,
                _ => line,
            };
            let text = trim(text);
            let indented = line.first().is_some_and(|&byte| is_space(byte));
            match text.first() {
                None | Some(b';' | b'#') => {}
                Some(_) if indented && !last_name.is_empty() => ini.add(section, last_name, text),
                Some(b'[') => {
                    let name = until_any(&text[1..], b"]");
                    if text.get(1 + name.len()) == Some(&b']') {
                        section = &name[..name.len().min(MAX_NAME)];
                        last_name = b"";
                    } else {
                        ini.set_error(number);
                    }
                }
                Some(_) => {
                    let name = until_any(text, b"=:");
                    if let Some(b'=' | b':') = text.get(name.len()) {
                        let value = until_any(&text[name.len() + 1..], b"");
                        let name = trim(name);
                        last_name = &name[..name.len().min(MAX_NAME)];
                        ini.add(section, name, trim(value));
                    } else {
                        ini.set_error(number);
                    }
                }
            }
        }
        ini
    }

    fn set_error(&mut self, line: usize) {
        if self.error_line == 0 {
            self.error_line = line;
        }
    }

    fn add(&mut self, section: &[u8], name: &[u8], value: &[u8]) {
        self.sections.insert(section.to_ascii_lowercase());
        self.values
            .entry(key(section, name))
            // Values of the same name are joined
            .and_modify(|old| {
                old.push(b'\n');
                old.extend(value);
            })
            .or_insert_with(|| value.to_owned());
    }

    /// Number of the first line with an error, 0 when there is none.
    pub fn error_line(&self) -> usize {
        self.error_line
    }

    /// Text of a value. Lower and upper case are the same in `section` and `name`.
    pub fn get(&self, section: &str, name: &str) -> Option<&[u8]> {
        self.get_in(section.as_bytes(), name)
    }

    /// Like [`Ini::get`] for a section that a value names, in the encoding of the file.
    pub fn get_in(&self, section: &[u8], name: &str) -> Option<&[u8]> {
        let value = self.values.get(&key(section, name.as_bytes()));
        value.map(Vec::as_slice)
    }

    /// Like [`Ini::get`], but an empty value counts as missing.
    pub fn get_string(&self, section: &str, name: &str) -> Option<&[u8]> {
        self.get(section, name).filter(|value| !value.is_empty())
    }

    /// The decimal number at the start of a value.
    pub fn get_integer(&self, section: &str, name: &str) -> Option<i64> {
        let value = self.get(section, name)?;
        let sign = usize::from(value.starts_with(b"-"));
        let digits = until(&value[sign..], |byte| !byte.is_ascii_digit());
        str::from_utf8(&value[..sign + digits.len()])
            .ok()?
            .parse()
            .ok()
    }

    /// `true`, `yes`, `on`, `1` or `false`, `no`, `off`, `0`.
    pub fn get_boolean(&self, section: &str, name: &str) -> Option<bool> {
        let value = self.get(section, name)?.to_ascii_lowercase();
        match value.as_slice() {
            b"true" | b"yes" | b"on" | b"1" => Some(true),
            b"false" | b"no" | b"off" | b"0" => Some(false),
            _ => None,
        }
    }

    /// Whether the section has at least one value.
    pub fn has_section(&self, section: &str) -> bool {
        let section = section.to_ascii_lowercase();
        self.sections.contains(section.as_bytes())
    }

    /// Name of the encoding that `RPG_RT.ini` sets for the game. It is a number there; a
    /// name such as `UTF-8` is ignored. `None` when it sets none: most games do not, and
    /// the encoding has to be detected.
    pub fn encoding(&self) -> Option<String> {
        let code_page = atoi(self.get("EasyRPG", "Encoding")?);
        (code_page != 0).then(|| encoding_name(code_page))
    }

    /// Title of the game in `RPG_RT.ini`.
    pub fn game_title(&self, encoding: Encoding) -> Option<String> {
        let title = self.get("RPG_RT", "GameTitle")?;
        Some(encoding.decode(title))
    }
}

fn key(section: &[u8], name: &[u8]) -> Vec<u8> {
    [section, b"=", name].concat().to_ascii_lowercase()
}

/// The text before the first byte with `stop`.
fn until(text: &[u8], stop: impl Fn(u8) -> bool) -> &[u8] {
    let end = text.iter().position(|&byte| stop(byte));
    &text[..end.unwrap_or(text.len())]
}

/// The text before the first of `ends` or before a comment: a `;` after white space.
fn until_any<'a>(text: &'a [u8], ends: &[u8]) -> &'a [u8] {
    let mut space = false;
    let end = text.iter().position(|&byte| {
        let comment = space && byte == b';';
        space = is_space(byte);
        comment || ends.contains(&byte)
    });
    &text[..end.unwrap_or(text.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_game_file() {
        let ini = Ini::parse(
            b"\xef\xbb\xbf[RPG_RT]\r\nGameTitle=\xb0\xa1 ;comment\r\nWinW = 640px\r\nFull:YES\r\n\
              [EasyRPG]\nEncoding=949\n",
        );
        assert_eq!(ini.error_line(), 0);
        assert_eq!(ini.encoding().unwrap(), "windows-949-2000");
        let korean = Encoding::for_name("windows-949-2000").unwrap();
        assert_eq!(ini.game_title(korean).unwrap(), "가");
        assert_eq!(ini.get_integer("rpg_rt", "winw"), Some(640));
        assert_eq!(ini.get_boolean("RPG_RT", "full"), Some(true));
        assert_eq!(ini.get("RPG_RT", "missing"), None);
        assert!(ini.has_section("easyrpg"));
    }

    #[test]
    fn odd_lines() {
        let ini = Ini::parse(b"a=1\n b ; no comment here\nA=\n[open\nnothing\n[s] x\n =2\nc=;3");
        assert_eq!(ini.get("", "a").unwrap(), b"1\nb ; no comment here\n");
        assert_eq!(ini.error_line(), 4);
        assert_eq!(ini.encoding(), None);
        assert_eq!(ini.get("s", "").unwrap(), b"2");
        assert_eq!(ini.get("s", "c").unwrap(), b";3");
        assert_eq!(ini.get_string("s", "d"), None);
        assert_eq!(ini.get_integer("s", "c"), None);
    }

    #[test]
    fn long_lines_and_names_are_cut() {
        let name = "n".repeat(60);
        let text = format!("{name}={}\n more\nz=1", "v".repeat(300));
        let ini = Ini::parse(text.as_bytes());
        assert_eq!(ini.get("", &name).unwrap().len(), 199 - 61);
        assert_eq!(ini.get("", &name[..49]).unwrap(), b"more");
        assert_eq!(ini.get_integer("", "z"), Some(1));
    }
}
