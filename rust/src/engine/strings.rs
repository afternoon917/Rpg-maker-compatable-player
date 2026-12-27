//! String variables of the Maniac patch: `src/game_strings.cpp`.
//!
//! Lengths and positions are numbers of characters.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

use super::game::Game;
use super::json::Json;
use super::output;
use super::pending_message::{Inserter, insert_values};
use super::regex::Regex;
use super::variables::{Op, Variables};
use crate::text::{atoi, read_line, read_utf8};

/// Limits of this port, because a damaged game could fill all memory: the highest ID of a string
/// that exists, the bytes of one string and those of all strings.
const MAX_ID: i32 = 1 << 22;
pub const MAX_LENGTH: usize = 1 << 24;
const MAX_TOTAL: usize = 1 << 27;

/// Limit of this port for one operation with many strings: the bytes it looks at
const MAX_WORK: usize = 1 << 28;

/// Limit of this port for the texts whose JSON values are kept, in bytes
const MAX_PARSED: usize = 1 << 23;

/// One of these limits is reached, or the original ends with an exception here. There is a
/// warning for it already, and the operation does nothing more.
#[derive(Debug, PartialEq, Eq)]
pub struct Stopped;

type Result<T> = std::result::Result<T, Stopped>;

fn too_large<T>() -> Result<T> {
    output::warning(format_args!("String variables: the text is too long"));
    Err(Stopped)
}

/// `Str_Params`: which string an operation changes, and whether the commands in the new text
/// (`\\N[1]`, `\\V[1]`) are replaced first, numbers in hexadecimal digits if wanted.
#[derive(Clone, Copy, Debug, Default)]
pub struct StringTarget {
    pub id: i32,
    pub hex: bool,
    pub extract: bool,
}

impl From<i32> for StringTarget {
    fn from(id: i32) -> Self {
        Self {
            id,
            ..Default::default()
        }
    }
}

pub struct Strings {
    /// Use [`Strings::set`] or [`assign`] to change one.
    pub values: BTreeMap<i32, String>,
    /// Bytes of all values
    total: usize,
    /// `_json_cache`: what was read from a string, with the length of its text. It stays until
    /// the string gets another text, except for [`append`].
    parsed: HashMap<i32, (usize, Json)>,
    warnings: Cell<i32>,
}

impl Default for Strings {
    fn default() -> Self {
        Self {
            values: BTreeMap::new(),
            total: 0,
            parsed: HashMap::new(),
            warnings: Cell::new(10),
        }
    }
}

impl Strings {
    fn warn_for(&self, id: i32) {
        if id <= 0 && self.warnings.get() > 0 {
            output::debug(format_args!("Invalid read strvar[{id}]!"));
            self.warnings.set(self.warnings.get() - 1);
        }
    }

    pub fn get(&self, id: i32) -> &str {
        self.warn_for(id);
        self.values.get(&id).map_or("", String::as_str)
    }

    pub fn get_indirect(&self, id: i32, variables: &Variables) -> &str {
        self.get(variables.get(id))
    }

    /// `GetWithMode`: 1 is the string `arg`, 2 that of the variable `arg`, others are `text`.
    pub fn get_with_mode<'a>(
        &'a self,
        text: &'a str,
        mode: i32,
        arg: i32,
        variables: &Variables,
    ) -> &'a str {
        match mode {
            1 => self.get(arg),
            2 => self.get_indirect(arg, variables),
            _ => text,
        }
    }

    /// `GetWithModeAndPos`: for 0 the next `arg` characters of `text`, which holds several
    /// arguments one after the other. `position` moves behind them.
    pub fn get_with_mode_and_position<'a>(
        &'a self,
        text: &'a str,
        mode: i32,
        arg: i32,
        position: &mut i32,
        variables: &Variables,
    ) -> &'a str {
        match mode {
            0 => {
                let start = skip(text, 0, *position);
                let end = start.and_then(|start| skip(text, start, arg));
                *position = position.wrapping_add(arg);
                // The original ends with an exception when nothing is left or `arg` is negative.
                start.zip(end).map_or("", |(start, end)| &text[start..end])
            }
            1 | 2 => self.get_with_mode("", mode, arg, variables),
            _ => "",
        }
    }

    /// `Set` without `extract`. A string that does not exist is not made for an empty text.
    pub fn set(&mut self, id: i32, text: String) -> Result<()> {
        let old = self.values.get(&id).map(String::len);
        if id <= 0 || (old.is_none() && text.is_empty()) {
            return Ok(());
        }
        self.change_length(id, old.unwrap_or(0), text.len())?;
        self.values.insert(id, text);
        self.parsed.remove(&id);
        Ok(())
    }

    fn change_length(&mut self, id: i32, old: usize, new: usize) -> Result<()> {
        let total = self.total.saturating_sub(old) + new;
        if new > old && (id > MAX_ID || new > MAX_LENGTH || total > MAX_TOTAL) {
            return too_large();
        }
        self.total = total;
        Ok(())
    }

    /// `ParseJson`: `None` if the text of the string is no JSON.
    pub fn parse_json(&mut self, id: i32) -> Option<&mut Json> {
        if !self.parsed.contains_key(&id) {
            let text = self.get(id);
            let (length, json) = (text.len(), Json::parse(text)?);
            let total: usize = self.parsed.values().map(|(length, _)| length).sum();
            if total + length > MAX_PARSED {
                self.parsed.clear();
            }
            self.parsed.insert(id, (length, json));
        }
        self.parsed.get_mut(&id).map(|(_, json)| json)
    }

    /// Whether the string is in `_json_cache`
    pub fn is_parsed(&self, id: i32) -> bool {
        self.parsed.contains_key(&id)
    }

    /// The values are read from the text again when they are needed.
    pub fn forget_json(&mut self, id: i32) {
        self.parsed.remove(&id);
    }

    /// `SetData`
    pub fn set_save_data(&mut self, save: Vec<String>) {
        self.total = save.iter().map(String::len).sum();
        self.values = (1..).zip(save).collect();
        self.parsed.clear();
    }

    /// `GetLcfData`
    pub fn save_data(&self) -> Vec<String> {
        let mut data = Vec::new();
        for (id, value) in &self.values {
            let index = (*id).max(1) as usize;
            if index >= data.len() {
                data.resize(index + 1, String::new());
            }
            data[index - 1] = value.clone();
        }
        data
    }
}

/// `Asg`
pub fn assign(game: &mut Game, target: StringTarget, text: &str) -> Result<()> {
    if target.id <= 0 {
        return Ok(());
    }
    let text = if target.extract {
        extract(game, text, target.hex)
    } else {
        text.to_owned()
    };
    game.strings.set(target.id, text)
}

/// `Cat`: to a string that exists already the text is added as it is, and its JSON values stay
/// the old ones.
pub fn append(game: &mut Game, target: StringTarget, text: &str) -> Result<()> {
    let Some(old) = game.strings.values.get(&target.id).map(String::len) else {
        return assign(game, target, text);
    };
    (game.strings).change_length(target.id, old, old + text.len())?;
    if let Some(value) = game.strings.values.get_mut(&target.id) {
        value.push_str(text);
    }
    Ok(())
}

fn set_variable(game: &mut Game, id: i32, value: i32) {
    game.variables.op(id, Op::Set, value);
    game.map.set_need_refresh_for_var_change(id);
}

/// `ToNum`
pub fn store_number(game: &mut Game, target: StringTarget, variable_id: i32) -> i32 {
    if target.id <= 0 {
        return -1;
    }
    let Some(text) = game.strings.values.get(&target.id) else {
        return 0;
    };
    let number = if target.hex {
        hexadecimal(text.as_bytes())
    } else {
        atoi(text.as_bytes())
    };
    set_variable(game, variable_id, number);
    number
}

/// `strtol` with the base 16; a number that is too large for `int` loses its upper bits.
fn hexadecimal(text: &[u8]) -> i32 {
    let is_space = |byte: &&u8| matches!(byte, b' ' | b'\t'..=b'\r');
    let text = &text[text.iter().take_while(is_space).count()..];
    let sign = if text.starts_with(b"-") { -1 } else { 1 };
    let unsigned = text.strip_prefix(b"-").or(text.strip_prefix(b"+"));
    let text = unsigned.unwrap_or(text);
    let digits = text.strip_prefix(b"0x").or(text.strip_prefix(b"0X"));
    let digits = digits.unwrap_or(text).iter();
    digits
        .map_while(|&byte| char::from(byte).to_digit(16))
        .fold(0_i64, |number, digit| {
            let digit = sign * i64::from(digit);
            number.saturating_mul(16).saturating_add(digit)
        }) as i32
}

/// What a command can do with one string or with several ones
#[derive(Clone, Copy, Debug)]
pub enum Operation<'a> {
    /// `Asg`
    Assign(&'a str),
    /// `Cat`
    Append(&'a str),
    /// `ToNum`
    ToNumber { variable: i32 },
    /// `GetLen`
    Length { variable: i32 },
    /// `InStr`
    Find {
        text: &'a str,
        variable: i32,
        begin: i32,
    },
    /// `Split`: the parts go into the string `output` and the next ones.
    Split {
        delimiter: &'a str,
        output: i32,
        variable: i32,
    },
    /// `ExMatch`: without an `output` only the place of the match is stored.
    Match {
        expression: &'a str,
        variable: i32,
        begin: i32,
        output: i32,
    },
}

/// What the steps of an operation with several strings share
#[derive(Default)]
struct Progress {
    /// The last expression, with its text
    regex: Option<(String, Regex)>,
    /// See [`MAX_WORK`].
    work: usize,
}

/// Does it for one string.
pub fn apply(game: &mut Game, target: StringTarget, operation: Operation) -> Result<()> {
    apply_step(game, target, operation, 0, &mut Progress::default())?;
    Ok(())
}

/// `RangeOp`: does it for the strings from `target` to `last`. The variables for the results
/// follow one after the other, except for `Find` and `Split`.
pub fn apply_to_range(
    game: &mut Game,
    mut target: StringTarget,
    mut last: i32,
    operation: Operation,
) -> Result<()> {
    game.strings.warn_for(target.id);
    game.strings.warn_for(last);
    if target.id <= 0 && last <= 0 {
        return Ok(());
    }
    (target.id, last) = (target.id.max(1), last.max(1));
    if target.id > last {
        (target.id, last) = (last, target.id);
    }
    let text = match operation {
        Operation::Assign(text) | Operation::Append(text) => text,
        Operation::Find { text, .. } => text,
        Operation::Match { expression, .. } => expression,
        _ => "",
    };
    let first = target.id;
    let mut progress = Progress::default();
    while target.id <= last {
        // Strings behind it do not exist, so that a result there would not fit either.
        if target.id > MAX_ID {
            return too_large();
        }
        let old = game.strings.values.get(&target.id).map_or(0, String::len);
        progress.work += text.len() + old;
        if progress.work > MAX_WORK {
            return too_large();
        }
        let index = target.id - first;
        let skipped = apply_step(game, target, operation, index, &mut progress)?;
        target.id = target.id.wrapping_add(skipped).saturating_add(1);
    }
    Ok(())
}

/// `index` counts the strings. Returns how many strings are left out after this one.
fn apply_step(
    game: &mut Game,
    target: StringTarget,
    operation: Operation,
    index: i32,
    progress: &mut Progress,
) -> Result<i32> {
    match operation {
        Operation::Assign(text) => assign(game, target, text)?,
        Operation::Append(text) => append(game, target, text)?,
        Operation::ToNumber { variable } => {
            store_number(game, target, variable.wrapping_add(index));
        }
        Operation::Length { variable } => {
            if target.id > 0 {
                let length = game.strings.get(target.id).chars().count() as i32;
                set_variable(game, variable.wrapping_add(index), length);
            }
        }
        Operation::Find {
            text,
            variable,
            begin,
        } => {
            if target.id > 0 {
                let place = find(game, target, text, begin, progress);
                set_variable(game, variable, place);
            }
        }
        Operation::Split {
            delimiter,
            output,
            variable,
        } => return split(game, target, delimiter, output, variable),
        Operation::Match {
            expression,
            variable,
            begin,
            output,
        } => {
            let variable = variable.wrapping_add(index);
            find_match(game, target, expression, variable, begin, output, progress)?;
        }
    }
    Ok(0)
}

fn find(game: &Game, target: StringTarget, text: &str, begin: i32, progress: &mut Progress) -> i32 {
    let extracted;
    let text = if target.extract {
        extracted = extract(game, text, target.hex);
        progress.work += extracted.len();
        &extracted
    } else {
        text
    };
    let string = game.strings.get(target.id);
    let start = match usize::try_from(begin) {
        Ok(0) => Some(0),
        // Behind the character before it
        Ok(begin) => (string.char_indices().nth(begin - 1)).map(|(at, c)| at + c.len_utf8()),
        Err(_) => None,
    };
    let found = start.and_then(|start| {
        let at = string[start..].find(text)?;
        Some(begin + string[start..start + at].chars().count() as i32)
    });
    found.unwrap_or(-1)
}

/// `Split`: returns the number of parts. Without a delimiter each character is a part, and the
/// whole string takes the place of the last one, which is not counted.
fn split(
    game: &mut Game,
    mut target: StringTarget,
    delimiter: &str,
    output: i32,
    variable: i32,
) -> Result<i32> {
    if target.id <= 0 {
        return Ok(-1);
    }
    let string = game.strings.get(target.id).to_owned();
    target.id = output;
    let mut rest = string.as_str();
    let mut count = 0;
    let mut add = |game: &mut Game, part: &str| {
        assign(game, target, part)?;
        target.id = target.id.wrapping_add(1);
        count += 1;
        Ok(())
    };
    if delimiter.is_empty() {
        for (at, character) in string.char_indices() {
            let end = at + character.len_utf8();
            if end < string.len() {
                add(game, &string[at..end])?;
            }
        }
    } else {
        while let Some((part, after)) = rest.split_once(delimiter) {
            add(game, part)?;
            rest = after;
        }
    }
    assign(game, target, rest)?;
    count += i32::from(!delimiter.is_empty());
    set_variable(game, variable, count);
    Ok(count)
}

/// `ExMatch`
fn find_match(
    game: &mut Game,
    mut target: StringTarget,
    expression: &str,
    variable: i32,
    begin: i32,
    output: i32,
    progress: &mut Progress,
) -> Result<()> {
    let expression = if target.extract {
        extract(game, expression, target.hex)
    } else {
        expression.to_owned()
    };
    let text = game.strings.get(target.id);
    let text: Vec<char> = substring(text, begin, i32::MAX).chars().collect();
    progress.work += expression.len();
    let regex = match &mut progress.regex {
        Some((known, regex)) if *known == expression => regex,
        _ => {
            let new = new_regex(&expression)?;
            &mut progress.regex.insert((expression, new)).1
        }
    };
    let Ok(found) = regex.search(&text) else {
        return too_large();
    };
    let (place, found) = match found {
        // As in the original a negative `begin` counts from the end above, but not here.
        Some(range) => (
            begin.wrapping_add(range.start as i32),
            text[range].iter().collect(),
        ),
        None => (-1, String::new()),
    };
    set_variable(game, variable, place);
    if output > 0 {
        target.id = output;
        assign(game, target, &found)?;
    }
    Ok(())
}

/// Where the original throws an exception that nobody catches, there is a warning here.
fn new_regex(expression: &str) -> Result<Regex> {
    Regex::new(expression).ok_or_else(|| {
        output::warning(format_args!("Invalid regular expression: {expression}"));
        Stopped
    })
}

/// `PopLine`: takes the first `count` lines away. The last one of them goes to the string `output`
/// if that is another one; it is empty if there are not so many.
pub fn pop_lines(game: &mut Game, target: StringTarget, count: i64, output: i32) -> Result<()> {
    if target.id <= 0 {
        return Ok(());
    }
    let text = game.strings.get(target.id).to_owned();
    let mut rest = text.as_bytes();
    let mut line = None;
    for _ in 0..count {
        line = read_line(&mut rest);
        if line.is_none() {
            break;
        }
    }
    let line = read_utf8(line.unwrap_or_default());
    assign(game, target, &text[text.len() - rest.len()..])?;
    if output != target.id {
        let id = output;
        assign(game, StringTarget { id, ..target }, &line)?;
    }
    Ok(())
}

/// `FromFile`: the content of a file in the folder `Text`, empty if it is missing. 0 is the encoding
/// of the game, others are UTF-8.
pub fn read_file(game: &Game, name: &str, encoding: i32) -> Result<String> {
    let Ok(file) = game.files.open_text(name) else {
        return Ok(String::new());
    };
    let mut bytes = Vec::new();
    // After an error the original also goes on with what it has.
    let _ = file.take(MAX_LENGTH as u64 + 1).read_to_end(&mut bytes);
    if bytes.len() > MAX_LENGTH {
        return too_large();
    }
    Ok(match encoding {
        0 => game.env.encoding.decode(&bytes),
        _ => read_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)),
    })
}

/// `ToFile`: into the folder `Text` of the saved games
pub fn write_file(game: &Game, target: StringTarget, name: &str, encoding: i32) {
    let text = game.strings.get(target.id);
    let mut path = String::from("Text/");
    if target.extract {
        path += &extract(game, name, target.hex);
    } else {
        path += name;
    }
    // Names always get this ending, except for an extension of EasyRPG.
    if game.env.has_easyrpg_extensions() && path.ends_with('*') {
        path.pop();
    } else {
        path += ".txt";
    }
    let result = match encoding {
        0 => (game.files.save).write_below(&path, &game.env.encoding.encode(text)),
        _ => (game.files.save).write_below(&path, text.as_bytes()),
    };
    if result.is_err() {
        output::warning(format_args!(
            "Maniac String Op ToFile failed. Cannot write to {path}"
        ));
    }
}

/// `Extract`: replaces the commands `\N[1]`, `\V[1]`, `\S[1]` and `\T[1]`.
pub fn extract(game: &Game, text: &str, as_hex: bool) -> String {
    let inserter = match as_hex {
        true => Inserter::ManiacHex,
        false => Inserter::Maniac,
    };
    insert_values(game, text, inserter)
}

/// `PrependMin`: fills the text up to `length` characters, for a negative one behind it.
pub fn prepend_min(text: String, length: i32, character: char) -> Result<String> {
    let missing = length.unsigned_abs() as usize;
    let missing = missing.saturating_sub(text.chars().count());
    if missing == 0 {
        return Ok(text);
    }
    if missing > MAX_LENGTH {
        return too_large();
    }
    let space = String::from(character).repeat(missing);
    Ok(if length < 0 {
        text + &space
    } else {
        space + &text
    })
}

/// `UTF8Skip`: the byte `count` characters behind the byte `start`, or the end. `None` where the
/// original gives a null pointer: for a negative number, and at the end if there are still some to
/// skip.
fn skip(text: &str, start: usize, count: i32) -> Option<usize> {
    let count = usize::try_from(count).ok()?;
    if count == 0 {
        return Some(start);
    }
    let rest = text[start..].chars();
    if rest.as_str().is_empty() {
        return None;
    }
    let skipped = rest.take(count).map(char::len_utf8);
    Some(start + skipped.sum::<usize>())
}

/// `AdjustIndex`: a negative one counts from the end.
fn adjust_index(text: &str, index: i32) -> i32 {
    if index >= 0 {
        return index;
    }
    let length = text.chars().count() as i64;
    (length + i64::from(index)).max(0) as i32
}

/// `Substring`
pub fn substring(text: &str, begin: i32, length: i32) -> &str {
    // The original crashes for a `begin` above 0 in an empty text.
    let Some(start) = skip(text, 0, adjust_index(text, begin)) else {
        return "";
    };
    let end = skip(text, start, length.max(0)).unwrap_or(text.len());
    &text[start..end]
}

/// `Insert`
pub fn insert(text: &str, new: &str, index: i32) -> String {
    // The original ends with an exception for a place above 0 in an empty text.
    let place = skip(text, 0, adjust_index(text, index)).unwrap_or(0);
    [&text[..place], new, &text[place..]].concat()
}

/// `Erase`
pub fn erase(text: &str, begin: i32, length: i32) -> String {
    let Some(start) = skip(text, 0, adjust_index(text, begin)) else {
        return text.to_owned();
    };
    let end = skip(text, start, length.max(0)).unwrap_or(text.len());
    [&text[..start], &text[end..]].concat()
}

/// `Utils::ReplaceAll`
pub fn replace_all(text: &str, search: &str, replacement: &str) -> Result<String> {
    if search.is_empty() {
        return Ok(text.to_owned());
    }
    let added = text
        .matches(search)
        .count()
        .saturating_mul(replacement.len());
    if added > MAX_LENGTH {
        return too_large();
    }
    Ok(text.replace(search, replacement))
}

/// `RegExReplace`
pub fn regex_replace(
    text: &str,
    expression: &str,
    replacement: &str,
    only_first: bool,
) -> Result<String> {
    let regex = new_regex(expression)?;
    let [text, replacement] = [text, replacement].map(|text| text.chars().collect::<Vec<_>>());
    let result = regex.replace(&text, &replacement, only_first, MAX_LENGTH);
    result.or_else(|_| too_large())
}

/// `join`: texts one after the other with `delimiter` between them. `count` strings follow each
/// other from `first` on, or with `as_numbers` variables.
pub fn join(
    game: &Game,
    delimiter: &str,
    first: i32,
    count: i32,
    as_numbers: bool,
) -> Result<String> {
    let mut result = String::new();
    let mut id = first;
    let mut count = count;
    if !as_numbers && delimiter.is_empty() && id < -10 {
        // Nothing is there, and there are only ten warnings.
        let missing = id.abs_diff(-10).min(count.max(0) as u32) as i32;
        id += missing;
        count -= missing;
    }
    for left in (0..count.max(0)).rev() {
        if as_numbers {
            result += &game.variables.get(id).to_string();
        } else if id > MAX_ID && delimiter.is_empty() {
            // Nothing is there.
            break;
        } else {
            result += game.strings.get(id);
        }
        id = id.wrapping_add(1);
        if left > 0 {
            result += delimiter;
        }
        if result.len() > MAX_LENGTH {
            return too_large();
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};

    fn game() -> Game {
        let mut game = game_with(database(), map_with(vec![]));
        game.env.config.patch_maniac = 1;
        game
    }

    #[test]
    fn parts_of_texts() {
        let text = "\u{e9}bcd";
        for (begin, length, part) in [
            (0, 2, "\u{e9}b"),
            (1, 99, "bcd"),
            (-3, 2, "bc"),
            (-99, 1, "\u{e9}"),
            (4, 1, ""),
            (99, 1, ""),
        ] {
            assert_eq!(substring(text, begin, length), part, "{begin} {length}");
        }
        assert_eq!(erase(text, 1, 2), "\u{e9}d");
        assert_eq!(insert(text, "--", 1), "\u{e9}--bcd");
        assert_eq!(insert(text, "--", 99), "\u{e9}bcd--");
        assert_eq!(prepend_min(text.into(), 6, '0').unwrap(), "00\u{e9}bcd");
        assert_eq!(prepend_min(text.into(), -6, '0').unwrap(), "\u{e9}bcd00");
        assert_eq!(replace_all("aaa", "a", "aa").unwrap(), "aaaaaa");
        // The original ends here.
        for begin in [-1, 0, 1] {
            assert_eq!(substring("", begin, 1), "");
            assert_eq!(insert("", "a", begin), "a");
        }
    }

    #[test]
    fn lines_and_parts() {
        let mut game = game();
        game.strings.set(1, "a\r\nb\nc".into()).unwrap();
        pop_lines(&mut game, 1.into(), 2, 2).unwrap();
        assert_eq!([1, 2].map(|id| game.strings.get(id)), ["c", "b"]);

        game.strings.set(3, "x,yy,".into()).unwrap();
        assert_eq!(split(&mut game, 3.into(), ",", 4, 1).unwrap(), 3);
        assert_eq!([4, 5, 6].map(|id| game.strings.get(id)), ["x", "yy", ""]);
        assert_eq!(game.variables.get(1), 3);
    }

    /// `GetLcfData` has one entry too many.
    #[test]
    fn saved_strings() {
        let mut strings = Strings::default();
        strings.set(3, "c".into()).unwrap();
        strings.set(2, String::new()).unwrap();
        assert_eq!(strings.save_data(), ["", "", "c", ""]);
        strings.set_save_data(vec!["a".into(), "b".into()]);
        assert_eq!([1, 2, 3].map(|id| strings.get(id)), ["a", "b", ""]);
    }

    #[test]
    fn json_is_read_again_after_a_change() {
        let mut strings = Strings::default();
        strings.set(1, "[1]".into()).unwrap();
        assert_eq!(
            strings.parse_json(1).unwrap().get_value("/0"),
            Ok("1".into())
        );
        strings.set(1, "[2]".into()).unwrap();
        assert_eq!(
            strings.parse_json(1).unwrap().get_value("/0"),
            Ok("2".into())
        );
        strings.set(1, "[2".into()).unwrap();
        assert!(strings.parse_json(1).is_none() && strings.parse_json(-1).is_none());
    }

    /// Commands that would take gigabytes or hours stop with a warning.
    #[test]
    fn limits() {
        let mut game = game();
        assert!(prepend_min("a".into(), i32::MIN, ' ').is_err());
        assert!(assign(&mut game, i32::MAX.into(), "a").is_err());
        assert!(assign(&mut game, i32::MAX.into(), "").is_ok());
        let text = "a".repeat(MAX_LENGTH);
        assert!(replace_all(&text, "a", "aa").is_err());
        assert!(regex_replace("aaaa", "a", &text, false).is_err());
        assert!(join(&game, &text, 1, 9, false).is_err());
        assign(&mut game, 1.into(), &text).unwrap();
        assert!(append(&mut game, 1.into(), "a").is_err());
        assert_eq!(game.strings.get(1).len(), MAX_LENGTH);
        assert!(join(&game, "-", 1, 9, false).is_err());
        let all = Operation::Assign(&text);
        assert!(apply_to_range(&mut game, 1.into(), i32::MAX, all).is_err());
        let all = Operation::Assign("b");
        assert!(apply_to_range(&mut game, i32::MIN.into(), i32::MAX, all).is_err());
        assert_eq!(join(&game, "", i32::MIN, i32::MAX, false).unwrap(), "");
        let matches = Operation::Match {
            expression: "(a+)+b",
            variable: 1,
            begin: 0,
            output: -1,
        };
        assign(&mut game, 5.into(), &"a".repeat(1000)).unwrap();
        assert!(apply(&mut game, 5.into(), matches).is_err());
    }
}
