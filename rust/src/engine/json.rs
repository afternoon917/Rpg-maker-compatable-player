//! Values in JSON texts: `src/json_helper.cpp` and the parts of nlohmann's `ordered_json` 3.11
//! which it uses.
//!
//! Texts come from the game, so nothing here calls itself: a text may consist of a million `[`.

use std::collections::HashMap;
use std::fmt::Write;

use super::output;

/// Limit of this port for the number of values in one text (each needs 32 bytes) and for the
/// number of elements by which one command makes an array longer.
const MAX_VALUES: usize = 1 << 21;

/// Limit of this port for the length of a text made from values, in bytes.
const MAX_TEXT: usize = 1 << 24;

/// An object of up to this many keys is searched from its start. The original always does this.
const SEARCHED_KEYS: usize = 32;

#[derive(Debug, Default, PartialEq)]
pub enum Json {
    #[default]
    Null,
    Bool(bool),
    Integer(i64),
    Unsigned(u64),
    Float(f64),
    String(String),
    Array(Array),
    Object(Object),
}

#[derive(Debug, Default, PartialEq)]
pub struct Array(Vec<Json>);

/// The keys stay in the order in which they were added.
#[derive(Debug, Default, PartialEq)]
pub struct Object(Vec<(String, Json)>);

/// What ends the original with an exception, or a limit of this port.
#[derive(Debug, PartialEq)]
pub enum JsonError {
    /// `~` without `0` or `1` after it
    Escape,
    /// The path leads through a value without elements, or has a wrong number for an array.
    Unresolved(String),
    TooLarge,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Escape => f.write_str("escape character '~' must be followed with '0' or '1'"),
            Self::Unresolved(token) => write!(f, "unresolved reference token '{token}'"),
            Self::TooLarge => f.write_str("too large"),
        }
    }
}

type Result<T> = std::result::Result<T, JsonError>;

impl Drop for Array {
    fn drop(&mut self) {
        drop_nested(&mut self.0);
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        if self.0.iter().any(|(_, value)| value.has_elements()) {
            drop_nested(&mut self.0.drain(..).map(|(_, value)| value).collect());
        }
    }
}

/// Drops the values one after the other, instead of each value from inside of its container.
fn drop_nested(values: &mut Vec<Json>) {
    if !values.iter().any(Json::has_elements) {
        return;
    }
    let mut waiting = std::mem::take(values);
    while let Some(value) = waiting.pop() {
        match value {
            Json::Array(mut array) => waiting.append(&mut array.0),
            Json::Object(mut object) => {
                waiting.extend(object.0.drain(..).map(|(_, value)| value));
            }
            _ => (),
        }
    }
}

impl Object {
    /// `operator[]`: a missing key is added.
    fn entry(&mut self, key: &str) -> &mut Json {
        let index = match self.0.iter().position(|(name, _)| name == key) {
            Some(index) => index,
            None => {
                self.0.push((key.to_owned(), Json::Null));
                self.0.len() - 1
            }
        };
        &mut self.0[index].1
    }
}

/// An object or array whose end was not read yet.
enum Open {
    Array(Vec<Json>),
    Object {
        entries: Vec<(String, Json)>,
        /// The entry that gets the next value: a key which is there twice keeps its first place.
        next: usize,
        /// Where the keys are, once there are many.
        index: HashMap<String, usize>,
    },
}

impl Open {
    fn set_key(&mut self, key: String) {
        let Self::Object {
            entries,
            next,
            index,
        } = self
        else {
            return;
        };
        let known = if entries.len() < SEARCHED_KEYS {
            entries.iter().position(|(name, _)| *name == key)
        } else {
            if index.is_empty() {
                let keys = entries.iter().map(|(name, _)| name.clone());
                *index = keys.zip(0..).collect();
            }
            index.get(&key).copied()
        };
        *next = known.unwrap_or(entries.len());
        if known.is_none() {
            if !index.is_empty() {
                index.insert(key.clone(), entries.len());
            }
            entries.push((key, Json::Null));
        }
    }

    fn add(&mut self, value: Json) {
        match self {
            Self::Array(values) => values.push(value),
            Self::Object { entries, next, .. } => {
                if let Some(entry) = entries.get_mut(*next) {
                    entry.1 = value;
                }
            }
        }
    }

    fn close(self) -> Json {
        match self {
            Self::Array(values) => Json::Array(Array(values)),
            Self::Object { entries, .. } => Json::Object(Object(entries)),
        }
    }
}

#[derive(PartialEq)]
enum Token {
    BeginArray,
    EndArray,
    BeginObject,
    EndObject,
    Colon,
    Comma,
    Value(Json),
    End,
}

struct Lexer<'a> {
    text: &'a str,
    at: usize,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// `scan`: `None` is an error.
    fn next(&mut self) -> Option<Token> {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
        // The text also ends at a NUL, whatever stands behind it.
        let Some(byte) = self.peek().filter(|&byte| byte != 0) else {
            return Some(Token::End);
        };
        let token = match byte {
            b'[' => Token::BeginArray,
            b']' => Token::EndArray,
            b'{' => Token::BeginObject,
            b'}' => Token::EndObject,
            b':' => Token::Colon,
            b',' => Token::Comma,
            b't' => return self.literal("true", Json::Bool(true)),
            b'f' => return self.literal("false", Json::Bool(false)),
            b'n' => return self.literal("null", Json::Null),
            b'"' => {
                self.at += 1;
                return self.string().map(|text| Token::Value(Json::String(text)));
            }
            b'-' | b'0'..=b'9' => return self.number().map(Token::Value),
            _ => return None,
        };
        self.at += 1;
        Some(token)
    }

    fn literal(&mut self, word: &str, value: Json) -> Option<Token> {
        self.text.as_bytes()[self.at..]
            .starts_with(word.as_bytes())
            .then(|| {
                self.at += word.len();
                Token::Value(value)
            })
    }

    /// `scan_string`, behind the quote
    fn string(&mut self) -> Option<String> {
        let mut result = String::new();
        loop {
            let rest = &self.text[self.at..];
            let length = rest
                .bytes()
                .position(|c| matches!(c, b'"' | b'\\' | 0..0x20))?;
            result.push_str(&rest[..length]);
            self.at += length + 1;
            match rest.as_bytes()[length] {
                b'"' => return Some(result),
                b'\\' => result.push(self.escape()?),
                _ => return None,
            }
        }
    }

    fn escape(&mut self) -> Option<char> {
        let letter = self.peek()?;
        self.at += 1;
        Some(match letter {
            b'"' | b'\\' | b'/' => char::from(letter),
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = self.code_unit()?;
                if (0xd800..0xdc00).contains(&first) {
                    if !self.text.as_bytes()[self.at..].starts_with(b"\\u") {
                        return None;
                    }
                    self.at += 2;
                    let second = self.code_unit()?;
                    char::decode_utf16([first, second]).next()?.ok()?
                } else {
                    char::from_u32(u32::from(first))?
                }
            }
            _ => return None,
        })
    }

    /// `get_codepoint`
    fn code_unit(&mut self) -> Option<u16> {
        let mut unit = 0;
        for _ in 0..4 {
            let digit = char::from(self.peek()?).to_digit(16)?;
            unit = unit << 4 | digit as u16;
            self.at += 1;
        }
        Some(unit)
    }

    /// How many digits are next. They are skipped.
    fn digits(&mut self) -> usize {
        let rest = &self.text.as_bytes()[self.at..];
        let count = rest.iter().take_while(|c| c.is_ascii_digit()).count();
        self.at += count;
        count
    }

    /// `scan_number`
    fn number(&mut self) -> Option<Json> {
        let start = self.at;
        let negative = self.peek() == Some(b'-');
        self.at += usize::from(negative);
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else if self.digits() == 0 {
            return None;
        }
        let mut integer = true;
        if self.peek() == Some(b'.') {
            self.at += 1;
            integer = false;
            if self.digits() == 0 {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            integer = false;
            self.at += usize::from(matches!(self.peek(), Some(b'+' | b'-')));
            if self.digits() == 0 {
                return None;
            }
        }
        let digits = &self.text[start..self.at];
        let whole = match (integer, negative) {
            (false, _) => None,
            (true, false) => digits.parse().ok().map(Json::Unsigned),
            (true, true) => digits.parse().ok().map(Json::Integer),
        };
        whole.or_else(|| {
            let number: f64 = digits.parse().ok()?;
            number.is_finite().then_some(Json::Float(number))
        })
    }
}

impl Json {
    /// `Parse`, or `json::parse` without exceptions
    pub fn parse(text: &str) -> Option<Self> {
        let mut lexer = Lexer {
            // The mark of the byte order at the start of files
            text: text.strip_prefix('\u{feff}').unwrap_or(text),
            at: 0,
        };
        let mut open: Vec<Open> = Vec::new();
        let mut count = 0;
        let mut token = lexer.next()?;
        loop {
            count += 1;
            if count > MAX_VALUES {
                return None;
            }
            let mut value = match token {
                Token::BeginArray => {
                    open.push(Open::Array(Vec::new()));
                    token = lexer.next()?;
                    if token != Token::EndArray {
                        continue;
                    }
                    open.pop()?.close()
                }
                Token::BeginObject => {
                    let mut object = Open::Object {
                        entries: Vec::new(),
                        next: 0,
                        index: HashMap::new(),
                    };
                    match lexer.next()? {
                        Token::EndObject => object.close(),
                        Token::Value(Self::String(key)) => {
                            object.set_key(key);
                            open.push(object);
                            token = Self::value_of_key(&mut lexer)?;
                            continue;
                        }
                        _ => return None,
                    }
                }
                Token::Value(value) => value,
                _ => return None,
            };
            // The value may be the last one of several containers.
            loop {
                let Some(container) = open.last_mut() else {
                    return (lexer.next()? == Token::End).then_some(value);
                };
                container.add(value);
                let is_array = matches!(container, Open::Array(_));
                match (lexer.next()?, is_array) {
                    (Token::Comma, true) => token = lexer.next()?,
                    (Token::Comma, false) => {
                        let Token::Value(Self::String(key)) = lexer.next()? else {
                            return None;
                        };
                        container.set_key(key);
                        token = Self::value_of_key(&mut lexer)?;
                    }
                    (Token::EndArray, true) | (Token::EndObject, false) => {
                        value = open.pop()?.close();
                        continue;
                    }
                    _ => return None,
                }
                break;
            }
        }
    }

    /// The first token of the value behind a key
    fn value_of_key(lexer: &mut Lexer) -> Option<Token> {
        (lexer.next()? == Token::Colon).then_some(())?;
        lexer.next()
    }

    fn has_elements(&self) -> bool {
        match self {
            Self::Array(array) => !array.0.is_empty(),
            Self::Object(object) => !object.0.is_empty(),
            _ => false,
        }
    }

    /// `dump`: as text without spaces, or with `indent` spaces for each level.
    pub fn dump(&self, indent: Option<usize>) -> Result<String> {
        enum Elements<'a> {
            Array(std::slice::Iter<'a, Json>),
            Object(std::slice::Iter<'a, (String, Json)>),
        }

        let mut text = String::new();
        let mut open: Vec<Elements> = Vec::new();
        let mut value = self;
        loop {
            match value {
                Self::Null => text.push_str("null"),
                Self::Bool(value) => text.push_str(if *value { "true" } else { "false" }),
                Self::Integer(value) => _ = write!(text, "{value}"),
                Self::Unsigned(value) => _ = write!(text, "{value}"),
                Self::Float(value) => write_float(&mut text, *value),
                Self::String(value) => write_escaped(&mut text, value),
                Self::Array(array) if array.0.is_empty() => text.push_str("[]"),
                Self::Object(object) if object.0.is_empty() => text.push_str("{}"),
                Self::Array(array) => {
                    text.push('[');
                    open.push(Elements::Array(array.0.iter()));
                }
                Self::Object(object) => {
                    text.push('{');
                    open.push(Elements::Object(object.0.iter()));
                }
            }
            let mut is_first = value.has_elements();
            value = loop {
                if text.len() > MAX_TEXT {
                    return Err(JsonError::TooLarge);
                }
                let depth = open.len();
                let line = |text: &mut String, depth: usize| {
                    if let Some(indent) = indent {
                        text.push('\n');
                        text.extend(std::iter::repeat_n(' ', indent * depth));
                    }
                };
                let Some(elements) = open.last_mut() else {
                    return Ok(text);
                };
                let (next, end) = match elements {
                    Elements::Array(values) => (values.next().map(|value| (None, value)), ']'),
                    Elements::Object(entries) => {
                        (entries.next().map(|(key, value)| (Some(key), value)), '}')
                    }
                };
                let Some((key, next)) = next else {
                    open.pop();
                    line(&mut text, depth - 1);
                    text.push(end);
                    continue;
                };
                if !std::mem::take(&mut is_first) {
                    text.push(',');
                }
                line(&mut text, depth);
                if let Some(key) = key {
                    write_escaped(&mut text, key);
                    text.push_str(if indent.is_some() { ": " } else { ":" });
                }
                break next;
            };
        }
    }

    /// `GetValueAsString`
    fn value_as_string(&self) -> Result<String> {
        Ok(match self {
            Self::String(value) => value.clone(),
            // Large numbers get negative here.
            Self::Unsigned(value) => (*value as i64).to_string(),
            Self::Float(value) => format!("{value:.6}"),
            _ => return self.dump(None),
        })
    }

    /// `GetJsonTarget`
    fn target(&mut self, path: &str) -> Result<Option<&mut Self>> {
        if path == "/" {
            return Ok(Some(self));
        }
        self.find(&pointer(path)?)
    }

    /// `json::contains` and `operator[]` with a path to a value which is there
    fn find(&mut self, tokens: &[String]) -> Result<Option<&mut Self>> {
        let mut value = self;
        for token in tokens {
            let next = match value {
                Self::Object(object) => {
                    let mut entries = object.0.iter_mut();
                    entries
                        .find(|(name, _)| name == token)
                        .map(|entry| &mut entry.1)
                }
                Self::Array(array) => {
                    let is_number = token.bytes().all(|c| c.is_ascii_digit());
                    if !is_number || token.len() > 1 && token.starts_with('0') {
                        return Ok(None);
                    }
                    array.0.get_mut(array_index(token)?)
                }
                _ => None,
            };
            match next {
                Some(next) => value = next,
                None => return Ok(None),
            }
        }
        Ok(Some(value))
    }

    /// `operator[]` with a path (`get_unchecked`): what is missing is added.
    fn find_or_add(&mut self, tokens: &[String]) -> Result<&mut Self> {
        let mut value = self;
        for token in tokens {
            if matches!(value, Self::Null) {
                let is_array = token == "-" || token.bytes().all(|c| c.is_ascii_digit());
                *value = if is_array {
                    Self::Array(Array::default())
                } else {
                    Self::Object(Object::default())
                };
            }
            value = match value {
                Self::Object(object) => object.entry(token),
                Self::Array(Array(values)) => {
                    let index = match token.as_str() {
                        "-" => values.len(),
                        token => array_index(token)?,
                    };
                    if index >= values.len() {
                        if index - values.len() >= MAX_VALUES {
                            return Err(JsonError::TooLarge);
                        }
                        values.resize_with(index + 1, Self::default);
                    }
                    &mut values[index]
                }
                _ => return Err(JsonError::Unresolved(token.clone())),
            };
        }
        Ok(value)
    }

    /// `GetValue`: empty if there is nothing at the path.
    pub fn get_value(&mut self, path: &str) -> Result<String> {
        match self.target(path)? {
            Some(value) => value.value_as_string(),
            None => Ok(String::new()),
        }
    }

    /// `SetValue`: the whole text after the change
    pub fn set_value(&mut self, path: &str, value: &str) -> Result<String> {
        let new = Self::parse(value).unwrap_or_else(|| Self::String(value.to_owned()));
        if path == "/" {
            *self = new;
        } else {
            *self.find_or_add(&pointer(path)?)? = new;
        }
        self.dump(None)
    }

    /// `GetLength`
    pub fn length(&mut self, path: &str) -> Result<usize> {
        Ok(match self.target(path)? {
            Some(Self::Array(array)) => array.0.len(),
            Some(Self::Object(object)) => object.0.len(),
            _ => 0,
        })
    }

    /// `GetKeys`: the numbers of the elements for an array
    pub fn keys(&mut self, path: &str) -> Result<Vec<String>> {
        Ok(match self.target(path)? {
            Some(Self::Array(array)) => (0..array.0.len()).map(|i| i.to_string()).collect(),
            Some(Self::Object(object)) => object.0.iter().map(|(key, _)| key.clone()).collect(),
            _ => Vec::new(),
        })
    }

    /// `GetType`: empty if there is nothing at the path.
    pub fn type_name(&mut self, path: &str) -> Result<&'static str> {
        Ok(match self.target(path)? {
            None => "",
            Some(Self::Object(_)) => "object",
            Some(Self::Array(_)) => "array",
            Some(Self::String(_)) => "string",
            Some(Self::Integer(_) | Self::Unsigned(_) | Self::Float(_)) => "number",
            Some(Self::Bool(_)) => "boolean",
            Some(Self::Null) => "null",
        })
    }

    /// `RemoveValue`: the whole text after the change, empty if there is nothing at the path.
    pub fn remove_value(&mut self, path: &str) -> Result<String> {
        if path == "/" {
            // The whole value is not removed but gets empty.
            *self = match self {
                Self::Null => Self::Null,
                Self::Bool(_) => Self::Bool(false),
                Self::Integer(_) => Self::Integer(0),
                Self::Unsigned(_) => Self::Unsigned(0),
                Self::Float(_) => Self::Float(0.0),
                Self::String(_) => Self::String(String::new()),
                Self::Array(_) => Self::Array(Array::default()),
                Self::Object(_) => Self::Object(Object::default()),
            };
            return self.dump(None);
        }
        let tokens = pointer(path)?;
        if self.find(&tokens)?.is_none() {
            return Ok(String::new());
        }
        if let Some((key, parent)) = tokens.split_last() {
            match self.find(parent)? {
                Some(Self::Object(object)) => object.0.retain(|(name, _)| name != key),
                Some(Self::Array(array)) => {
                    let index = array_index(key)?;
                    if index < array.0.len() {
                        array.0.remove(index);
                    }
                }
                _ => (),
            }
        }
        self.dump(None)
    }

    /// `PushValue`: the whole text after the change, empty if there is no array at the path.
    pub fn push_value(&mut self, path: &str, value: &str) -> Result<String> {
        match self.target(path)? {
            Some(Self::Array(array)) => {
                array
                    .0
                    .push(Self::parse(value).unwrap_or_else(|| Self::String(value.to_owned())));
            }
            Some(_) => {
                output::warning(format_args!(
                    "JSON: Path does not point to an array: {path}"
                ));
                return Ok(String::new());
            }
            None => return Ok(String::new()),
        }
        self.dump(None)
    }

    /// `PopValue`: the whole text after the change and the removed value, both empty if there is
    /// no array with elements at the path.
    pub fn pop_value(&mut self, path: &str) -> Result<(String, String)> {
        let last = match self.target(path)? {
            Some(Self::Array(array)) => array.0.pop(),
            Some(_) => None,
            None => return Ok(Default::default()),
        };
        let Some(last) = last else {
            output::warning(format_args!(
                "JSON: Path does not point to a non-empty array: {path}"
            ));
            return Ok(Default::default());
        };
        Ok((self.dump(None)?, last.value_as_string()?))
    }

    /// `Contains`
    pub fn contains(&mut self, path: &str) -> Result<bool> {
        Ok(self.target(path)?.is_some())
    }
}

/// `CheckJsonPointer`
pub fn check_pointer(path: &str) -> bool {
    if path.is_empty() {
        output::warning(format_args!("JSON: Empty json pointer at: {path}"));
        return false;
    }
    if !path.starts_with('/') {
        output::warning(format_args!("JSON: Json pointer must start with /: {path}"));
        return false;
    }
    true
}

/// `json_pointer::split`: the parts of a path, which starts with `/`.
fn pointer(path: &str) -> Result<Vec<String>> {
    path.strip_prefix('/')
        .unwrap_or(path)
        .split('/')
        .map(|token| {
            let mut escapes = token.split('~').skip(1);
            if !escapes.all(|rest| rest.starts_with(['0', '1'])) {
                return Err(JsonError::Escape);
            }
            Ok(token.replace("~1", "/").replace("~0", "~"))
        })
        .collect()
}

/// `json_pointer::array_index`
fn array_index(token: &str) -> Result<usize> {
    let is_number = token.bytes().all(|c| c.is_ascii_digit());
    if is_number
        && (token.len() == 1 || !token.starts_with('0'))
        && let Ok(index) = token.parse()
    {
        return Ok(index);
    }
    Err(JsonError::Unresolved(token.to_owned()))
}

/// `dump_escaped` with the quotes
fn write_escaped(text: &mut String, value: &str) {
    text.push('"');
    let mut rest = value;
    while let Some(at) = rest
        .bytes()
        .position(|c| matches!(c, b'"' | b'\\' | 0..0x20))
    {
        text.push_str(&rest[..at]);
        match rest.as_bytes()[at] {
            8 => text.push_str("\\b"),
            b'\t' => text.push_str("\\t"),
            b'\n' => text.push_str("\\n"),
            12 => text.push_str("\\f"),
            b'\r' => text.push_str("\\r"),
            b'"' => text.push_str("\\\""),
            b'\\' => text.push_str("\\\\"),
            control => _ = write!(text, "\\u{control:04x}"),
        }
        rest = &rest[at + 1..];
    }
    text.push_str(rest);
    text.push('"');
}

/// `dump_float`: `to_chars` and `format_buffer`
fn write_float(text: &mut String, value: f64) {
    if value.is_sign_negative() {
        text.push('-');
    }
    let value = value.abs();
    if value == 0.0 {
        text.push_str("0.0");
        return;
    }
    let (digits, exponent) = float::shortest(value);
    let digits = std::str::from_utf8(&digits).unwrap_or_default();
    let length = digits.len() as i32;
    // Where the point is
    let point = length + exponent;
    if length <= point && point <= f64::DIGITS as i32 {
        text.push_str(digits);
        text.extend(std::iter::repeat_n('0', exponent as usize));
        text.push_str(".0");
    } else if 0 < point && point <= f64::DIGITS as i32 {
        let (whole, rest) = digits.split_at(point as usize);
        _ = write!(text, "{whole}.{rest}");
    } else if -4 < point && point <= 0 {
        text.push_str("0.");
        text.extend(std::iter::repeat_n('0', -point as usize));
        text.push_str(digits);
    } else {
        let (first, rest) = digits.split_at(1);
        text.push_str(first);
        if !rest.is_empty() {
            _ = write!(text, ".{rest}");
        }
        let sign = if point < 1 { '-' } else { '+' };
        _ = write!(text, "e{sign}{:02}", (point - 1).unsigned_abs());
    }
}

/// `detail/conversions/to_chars.hpp`: the digits of a floating point number with the algorithm
/// Grisu2. It does not find the shortest digits for all numbers, so the ones of Rust differ.
mod float {
    #[derive(Clone, Copy)]
    struct Number {
        f: u64,
        e: i32,
    }

    impl Number {
        const fn new(f: u64, e: i32) -> Self {
            Self { f, e }
        }

        /// The upper half of the product, rounded
        fn mul(self, other: Self) -> Self {
            let product = u128::from(self.f) * u128::from(other.f) + (1 << 63);
            Self::new((product >> 64) as u64, self.e + other.e + 64)
        }

        fn normalize(self) -> Self {
            let shift = self.f.leading_zeros();
            Self::new(self.f << shift, self.e - shift as i32)
        }

        fn normalize_to(self, e: i32) -> Self {
            Self::new(self.f << (self.e - e), e)
        }
    }

    /// `kCachedPowers`: numbers `f * 2^e` close to `10^k`
    const POWERS: [(u64, i32, i32); 79] = [
        (0xab70_fe17_c79a_c6ca, -1060, -300),
        (0xff77_b1fc_bebc_dc4f, -1034, -292),
        (0xbe56_91ef_416b_d60c, -1007, -284),
        (0x8dd0_1fad_907f_fc3c, -980, -276),
        (0xd351_5c28_3155_9a83, -954, -268),
        (0x9d71_ac8f_ada6_c9b5, -927, -260),
        (0xea9c_2277_23ee_8bcb, -901, -252),
        (0xaecc_4991_4078_536d, -874, -244),
        (0x823c_1279_5db6_ce57, -847, -236),
        (0xc210_9436_4dfb_5637, -821, -228),
        (0x9096_ea6f_3848_984f, -794, -220),
        (0xd774_85cb_2582_3ac7, -768, -212),
        (0xa086_cfcd_97bf_97f4, -741, -204),
        (0xef34_0a98_172a_ace5, -715, -196),
        (0xb238_67fb_2a35_b28e, -688, -188),
        (0x84c8_d4df_d2c6_3f3b, -661, -180),
        (0xc5dd_4427_1ad3_cdba, -635, -172),
        (0x936b_9fce_bb25_c996, -608, -164),
        (0xdbac_6c24_7d62_a584, -582, -156),
        (0xa3ab_6658_0d5f_daf6, -555, -148),
        (0xf3e2_f893_dec3_f126, -529, -140),
        (0xb5b5_ada8_aaff_80b8, -502, -132),
        (0x8762_5f05_6c7c_4a8b, -475, -124),
        (0xc9bc_ff60_34c1_3053, -449, -116),
        (0x964e_858c_91ba_2655, -422, -108),
        (0xdff9_7724_7029_7ebd, -396, -100),
        (0xa6df_bd9f_b8e5_b88f, -369, -92),
        (0xf8a9_5fcf_8874_7d94, -343, -84),
        (0xb944_7093_8fa8_9bcf, -316, -76),
        (0x8a08_f0f8_bf0f_156b, -289, -68),
        (0xcdb0_2555_6531_31b6, -263, -60),
        (0x993f_e2c6_d07b_7fac, -236, -52),
        (0xe45c_10c4_2a2b_3b06, -210, -44),
        (0xaa24_2499_6973_92d3, -183, -36),
        (0xfd87_b5f2_8300_ca0e, -157, -28),
        (0xbce5_0864_9211_1aeb, -130, -20),
        (0x8cbc_cc09_6f50_88cc, -103, -12),
        (0xd1b7_1758_e219_652c, -77, -4),
        (0x9c40_0000_0000_0000, -50, 4),
        (0xe8d4_a510_0000_0000, -24, 12),
        (0xad78_ebc5_ac62_0000, 3, 20),
        (0x813f_3978_f894_0984, 30, 28),
        (0xc097_ce7b_c907_15b3, 56, 36),
        (0x8f7e_32ce_7bea_5c70, 83, 44),
        (0xd5d2_38a4_abe9_8068, 109, 52),
        (0x9f4f_2726_179a_2245, 136, 60),
        (0xed63_a231_d4c4_fb27, 162, 68),
        (0xb0de_6538_8cc8_ada8, 189, 76),
        (0x83c7_088e_1aab_65db, 216, 84),
        (0xc45d_1df9_4271_1d9a, 242, 92),
        (0x924d_692c_a61b_e758, 269, 100),
        (0xda01_ee64_1a70_8dea, 295, 108),
        (0xa26d_a399_9aef_774a, 322, 116),
        (0xf209_787b_b47d_6b85, 348, 124),
        (0xb454_e4a1_79dd_1877, 375, 132),
        (0x865b_8692_5b9b_c5c2, 402, 140),
        (0xc835_53c5_c896_5d3d, 428, 148),
        (0x952a_b45c_fa97_a0b3, 455, 156),
        (0xde46_9fbd_99a0_5fe3, 481, 164),
        (0xa59b_c234_db39_8c25, 508, 172),
        (0xf6c6_9a72_a398_9f5c, 534, 180),
        (0xb7dc_bf53_54e9_bece, 561, 188),
        (0x88fc_f317_f222_41e2, 588, 196),
        (0xcc20_ce9b_d35c_78a5, 614, 204),
        (0x9816_5af3_7b21_53df, 641, 212),
        (0xe2a0_b5dc_971f_303a, 667, 220),
        (0xa8d9_d153_5ce3_b396, 694, 228),
        (0xfb9b_7cd9_a4a7_443c, 720, 236),
        (0xbb76_4c4c_a7a4_4410, 747, 244),
        (0x8bab_8eef_b640_9c1a, 774, 252),
        (0xd01f_ef10_a657_842c, 800, 260),
        (0x9b10_a4e5_e991_3129, 827, 268),
        (0xe710_9bfb_a19c_0c9d, 853, 276),
        (0xac28_20d9_623b_f429, 880, 284),
        (0x8044_4b5e_7aa7_cf85, 907, 292),
        (0xbf21_e440_03ac_dd2d, 933, 300),
        (0x8e67_9c2f_5e44_ff8f, 960, 308),
        (0xd433_179d_9c8c_b841, 986, 316),
        (0x9e19_db92_b4e3_1ba9, 1013, 324),
    ];

    /// `get_cached_power_for_binary_exponent`
    fn cached_power(e: i32) -> (Number, i32) {
        let f = -60 - e - 1;
        let k = f * 78913 / (1 << 18) + i32::from(f > 0);
        let (f, e, k) = POWERS[((300 + k + 7) / 8) as usize];
        (Number::new(f, e), k)
    }

    /// `grisu2` with `compute_boundaries`: the digits and the power of ten to multiply with, for
    /// a finite number above 0
    pub fn shortest(value: f64) -> (Vec<u8>, i32) {
        const HIDDEN: u64 = 1 << 52;
        const BIAS: i32 = 1075;

        let bits = value.to_bits();
        let e = (bits >> 52) as i32;
        let f = bits & (HIDDEN - 1);
        let v = if e == 0 {
            Number::new(f, 1 - BIAS)
        } else {
            Number::new(f + HIDDEN, e - BIAS)
        };
        let plus = Number::new(2 * v.f + 1, v.e - 1).normalize();
        let minus = if f == 0 && e > 1 {
            Number::new(4 * v.f - 1, v.e - 2)
        } else {
            Number::new(2 * v.f - 1, v.e - 1)
        };
        let minus = minus.normalize_to(plus.e);

        let (power, k) = cached_power(plus.e);
        let w = v.normalize().mul(power);
        let minus = minus.mul(power).f + 1;
        let plus = plus.mul(power);
        digits(minus, w, Number::new(plus.f - 1, plus.e), -k)
    }

    /// `grisu2_digit_gen`
    fn digits(minus: u64, w: Number, plus: Number, mut exponent: i32) -> (Vec<u8>, i32) {
        let mut digits = Vec::with_capacity(17);
        let mut delta = plus.f - minus;
        let mut dist = plus.f - w.f;
        let shift = -plus.e as u32;
        let one = 1_u64 << shift;
        let mut whole = plus.f >> shift;
        let mut part = plus.f & (one - 1);

        let mut n = whole.checked_ilog10().unwrap_or(0) as i32 + 1;
        let mut power = 10_u64.pow(n as u32 - 1);
        while n > 0 {
            digits.push(b'0' + (whole / power) as u8);
            whole %= power;
            n -= 1;
            let rest = (whole << shift) + part;
            if rest <= delta {
                exponent += n;
                round(&mut digits, dist, delta, rest, power << shift);
                return (digits, exponent);
            }
            power /= 10;
        }
        loop {
            part *= 10;
            digits.push(b'0' + (part >> shift) as u8);
            part &= one - 1;
            exponent -= 1;
            delta *= 10;
            dist *= 10;
            if part <= delta {
                break;
            }
        }
        round(&mut digits, dist, delta, part, one);
        (digits, exponent)
    }

    /// `grisu2_round`
    fn round(digits: &mut [u8], dist: u64, delta: u64, mut rest: u64, ten: u64) {
        let Some(last) = digits.last_mut() else {
            return;
        };
        while rest < dist
            && delta - rest >= ten
            && (rest + ten < dist || dist - rest > rest + ten - dist)
        {
            *last -= 1;
            rest += ten;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBJECT: &str = r#"{
        "name": "Aina",
        "level": 5,
        "class": null,
        "active": true,
        "atk": [1, 5, 10, 30, 20],
        "skills": [{"name": "Sword", "atk": 10}, {"name": "Fireball", "atk": 20}]
    }"#;

    fn json(text: &str) -> Json {
        Json::parse(text).unwrap()
    }

    fn written(text: &str) -> String {
        json(text).dump(None).unwrap()
    }

    /// The cases of `tests/json.cpp`, as all below with paths of [`OBJECT`]
    #[test]
    fn values_are_read() {
        let mut object = json(OBJECT);
        for (path, value, kind, length) in [
            ("/name", "Aina", "string", 0),
            ("/level", "5", "number", 0),
            ("/active", "true", "boolean", 0),
            ("/class", "null", "null", 0),
            ("/atk", "[1,5,10,30,20]", "array", 5),
            ("/skills/0", r#"{"name":"Sword","atk":10}"#, "object", 2),
            ("/missing", "", "", 0),
            ("/atk/42", "", "", 0),
            ("/skills/2", "", "", 0),
        ] {
            assert_eq!(object.get_value(path).unwrap(), value, "{path}");
            assert_eq!(object.type_name(path).unwrap(), kind, "{path}");
            assert_eq!(object.length(path).unwrap(), length, "{path}");
            assert_eq!(object.contains(path).unwrap(), !kind.is_empty(), "{path}");
        }
        assert!(object.contains("/").unwrap());
        assert_eq!(object.get_value("/atk/missing").unwrap(), "");
        assert_eq!(object.keys("/atk").unwrap(), ["0", "1", "2", "3", "4"]);
        assert_eq!(object.keys("/skills/0").unwrap(), ["name", "atk"]);
        assert!(object.keys("/name").unwrap().is_empty());
        assert!(object.keys("/missing").unwrap().is_empty());
        let mut list = json(r#"[1, 2, {"name": "Aina"}]"#);
        assert_eq!(list.get_value("/2/name").unwrap(), "Aina");
    }

    #[test]
    fn values_are_changed() {
        let mut object = json(OBJECT);
        for (path, value) in [
            ("/name", "Easy"),
            ("/level", "A"),
            ("/active", "false"),
            ("/atk/0", "3"),
            ("/missing", "1"),
            ("/atk/6", "50"),
            ("/obj", r#"{"key":"value"}"#),
        ] {
            object.set_value(path, value).unwrap();
            assert_eq!(object.get_value(path).unwrap(), value, "{path}");
        }
        let atk = object.get_value("/atk").unwrap();
        assert_eq!(atk, "[3,5,10,30,20,null,50]");
        assert_eq!(object.get_value("/obj/key").unwrap(), "value");
        // The new key is the last one.
        assert_eq!(object.keys("/").unwrap().last().unwrap(), "obj");

        let mut object = json(OBJECT);
        assert_eq!(object.push_value("/name", "Easy").unwrap(), "");
        assert_eq!(object.remove_value("/missing").unwrap(), "");
        assert_eq!(object, json(OBJECT));
        assert!(!object.push_value("/atk", "3").unwrap().is_empty());
        for element in ["3", "20", "30", "10", "5", "1"] {
            let (text, popped) = object.pop_value("/atk").unwrap();
            assert_eq!((text.is_empty(), popped.as_str()), (false, element));
        }
        let nothing = (String::new(), String::new());
        for path in ["/atk", "/name", "/missing"] {
            assert_eq!(object.pop_value(path).unwrap(), nothing, "{path}");
        }
        object.remove_value("/skills/0/name").unwrap();
        object.remove_value("/skills/1").unwrap();
        assert_eq!(object.get_value("/skills").unwrap(), r#"[{"atk":10}]"#);
        assert_eq!(object.remove_value("/").unwrap(), "{}");
    }

    #[test]
    fn numbers_are_written_as_in_the_original() {
        for (number, expected) in [
            ("1", "1"),
            ("-0", "0"),
            ("-0.0", "-0.0"),
            ("1.0", "1.0"),
            ("1e3", "1000.0"),
            ("0.1", "0.1"),
            ("1e15", "1e+15"),
            ("1e14", "100000000000000.0"),
            ("0.0001", "0.0001"),
            ("0.00001", "1e-05"),
            ("1.5e300", "1.5e+300"),
            ("9223372036854775807", "9223372036854775807"),
            ("18446744073709551615", "18446744073709551615"),
            ("18446744073709551616", "1.8446744073709552e+19"),
            ("-9223372036854775809", "-9.223372036854776e+18"),
        ] {
            assert_eq!(written(number), expected, "{number}");
        }
        for wrong in ["01", "1.", ".5", "+1", "1e", "-", "1e999", "NaN", "0x1"] {
            assert_eq!(Json::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn texts_and_keys() {
        // The first place and the last value of a key count.
        assert_eq!(written(r#"{"b":1,"a":2,"b":3}"#), r#"{"b":3,"a":2}"#);
        assert_eq!(
            written(r#""\u0041\u00e9\ud83d\ude00\/""#),
            "\"A\u{e9}\u{1f600}/\""
        );
        assert_eq!(
            written(r#""\n\u0001\"\\\u007f""#),
            "\"\\n\\u0001\\\"\\\\\u{7f}\""
        );
        for wrong in [
            r#""\ud83d""#,
            r#""\ude00""#,
            r#""\x""#,
            "\"\n\"",
            "\"a",
            "[1,]",
            "{\"a\":1,}",
            "{a:1}",
            "[1] 2",
            "",
        ] {
            assert_eq!(Json::parse(wrong), None, "{wrong}");
        }
        let pretty = json(r#"{"a":[1,{}],"b":[]}"#).dump(Some(2)).unwrap();
        assert_eq!(
            pretty,
            "{\n  \"a\": [\n    1,\n    {}\n  ],\n  \"b\": []\n}"
        );
    }

    #[test]
    fn paths_with_mistakes() {
        assert!(check_pointer("/a/0") && !check_pointer("a") && !check_pointer(""));
        let mut object = json(r#"{"a/b":{"~":1},"n":1,"l":[1]}"#);
        assert_eq!(object.get_value("/a~1b/~0").unwrap(), "1");
        // The original ends with an exception here.
        assert_eq!(object.get_value("/a~2"), Err(JsonError::Escape));
        assert!(object.set_value("/n/x", "1").is_err());
        assert!(object.set_value("/l/x", "1").is_err());
    }

    /// Neither reading, writing nor deleting fills the stack, nor does one path fill the memory.
    #[test]
    fn deep_and_long_ones() {
        const DEPTH: usize = 1_000_000;
        let text = "[".repeat(DEPTH) + &"]".repeat(DEPTH);
        let value = json(&text);
        assert!(value.dump(None).unwrap() == text);
        assert_eq!(value.dump(Some(2)), Err(JsonError::TooLarge));
        assert_eq!(Json::parse(&"[".repeat(DEPTH)), None);
        assert_eq!(Json::parse(&"{\"a\":".repeat(DEPTH)), None);
        let mut list = json("[]");
        assert_eq!(list.set_value("/4000000000", "1"), Err(JsonError::TooLarge));
    }
}
