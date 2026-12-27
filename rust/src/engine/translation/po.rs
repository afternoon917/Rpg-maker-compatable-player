//! Files of translations (`.po`): the class `Dictionary` of the original.
//!
//! Everything is bytes, because the files are as damaged as any other file of a game.

use std::collections::HashMap;

use crate::text::{read_line, trim};

/// The translations of one file, by context and original text. Without a context that is empty.
#[derive(Debug, Default)]
pub struct Dictionary {
    entries: HashMap<Vec<u8>, HashMap<Vec<u8>, Vec<u8>>>,
}

impl Dictionary {
    /// `FromPo`. `path` is for the messages about errors, the first one ends the program.
    pub fn read(bytes: &[u8], path: &str) -> Result<Self, String> {
        let mut reader = Reader {
            path,
            rest: bytes,
            line: b"",
            number: 0,
        };
        let mut dictionary = Self::default();
        // The first entry belongs to the file itself
        while !reader.starts_with("msgstr") {
            if !reader.next() {
                return Ok(dictionary);
            }
        }
        while let Some(entry) = reader.entry()? {
            // Without a translation the original stays
            if !entry.translation.is_empty() {
                let entries = dictionary.entries.entry(entry.context).or_default();
                entries.insert(entry.original, entry.translation);
            }
        }
        Ok(dictionary)
    }

    pub fn find(&self, context: &str, original: &str) -> Option<&[u8]> {
        let entries = self.entries.get(context.as_bytes())?;
        entries.get(original.as_bytes()).map(Vec::as_slice)
    }
}

#[derive(Default)]
struct Entry {
    context: Vec<u8>,
    original: Vec<u8>,
    translation: Vec<u8>,
}

struct Reader<'a> {
    path: &'a str,
    rest: &'a [u8],
    /// The line that was read last, as it is in the file
    line: &'a [u8],
    /// Its number
    number: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> bool {
        let line = read_line(&mut self.rest);
        self.number += usize::from(line.is_some());
        self.line = line.unwrap_or(self.line);
        line.is_some()
    }

    fn starts_with(&self, word: &str) -> bool {
        trim(self.line).starts_with(word.as_bytes())
    }

    /// The next entry, `None` at the end of the file. One that is not complete there is lost.
    fn entry(&mut self) -> Result<Option<Entry>, String> {
        let mut entry = Entry::default();
        let mut has_context = false;
        while self.next() {
            if self.starts_with("msgid") {
                if self.read_original(&mut entry)? {
                    self.read_translation(&mut entry)?;
                    return Ok(Some(entry));
                }
            } else if has_context && self.starts_with("msgstr") {
                self.read_translation(&mut entry)?;
                return Ok(Some(entry));
            } else if !has_context && self.starts_with("msgctxt") {
                entry.context = self.text("msgctxt".len())?;
                has_context = true;
            }
        }
        Ok(None)
    }

    /// `read_msgid`: the text in this line and the next ones. True when the translation comes, or
    /// an empty line, for which reading that is an error.
    fn read_original(&mut self, entry: &mut Entry) -> Result<bool, String> {
        entry.original = self.text("msgid".len())?;
        while self.next() {
            if trim(self.line).is_empty() || self.starts_with("msgstr") {
                return Ok(true);
            }
            entry.original.extend(self.text(0)?);
        }
        Ok(false)
    }

    /// `read_msgstr`: up to an empty line or a comment
    fn read_translation(&mut self, entry: &mut Entry) -> Result<(), String> {
        entry.translation = self.text("msgstr".len())?;
        while self.next() && !trim(self.line).is_empty() && !self.starts_with("#") {
            entry.translation.extend(self.text(0)?);
        }
        Ok(())
    }

    /// `extract_string`: what stands in quotes in the line behind `start` bytes. The rest of the
    /// line does not matter.
    fn text(&self, start: usize) -> Result<Vec<u8>, String> {
        let line = trim(self.line).get(start..).unwrap_or_default();
        if line.is_empty() {
            return Err(format!(
                "{}\n\nParse error (Line {}) is empty",
                self.path, self.number
            ));
        }
        let quote = line.iter().position(|&byte| byte != b' ');
        // Only spaces cannot be: they were taken away at both ends
        let quote = quote.unwrap_or_default();
        if line[quote] != b'"' {
            return Err(self.unexpected("\"", line[quote]));
        }
        let mut text = Vec::new();
        let mut bytes = line[quote + 1..].iter();
        while let Some(&byte) = bytes.next() {
            text.push(match byte {
                b'"' => return Ok(text),
                b'\\' => match bytes.next() {
                    Some(b'n') => b'\n',
                    Some(&byte @ (b'\\' | b'"')) => byte,
                    Some(&byte) => return Err(self.unexpected("\\, \\n or \"", byte)),
                    None => break,
                },
                byte => byte,
            });
        }
        Err(self.error(": Unterminated line"))
    }

    fn unexpected(&self, expected: &str, got: u8) -> String {
        let got = String::from_utf8_lossy(&[got]).into_owned();
        self.error(&format!(": Expected {expected}, got \"{got}\""))
    }

    fn error(&self, what: &str) -> String {
        let line = String::from_utf8_lossy(self.line);
        let (path, number) = (self.path, self.number);
        format!("{path}\n\nParse error (Line {number}){what}:\n{line}")
    }
}
