//! The configuration file, `wildmidi.cfg` or `timidity.cfg` (`load_config` of WildMidi).

use std::collections::HashMap;

use super::Load;

/// How deep `source` lines go. The original has no limit and runs out of stack.
const MAX_DEPTH: u32 = 16;
/// All files of a configuration together, so that `source` lines cannot read forever.
const MAX_BYTES: usize = 16 << 20;

/// `SAMPLE_LOOP` and the other bits of the sample modes that are used after loading
pub const LOOP: u8 = 0x04;
pub const SUSTAIN: u8 = 0x20;
pub const ENVELOPE: u8 = 0x40;
pub const CLAMPED: u8 = 0x80;

/// One instrument line (`struct _patch` without what is loaded later).
#[derive(Clone, Debug, Default)]
pub struct PatchDef {
    pub file: String,
    /// The key that is played instead of the one in the song, 0 for none
    pub note: u8,
    pub keep: u8,
    pub remove: u8,
    /// `env_time0` to `env_time5` in milliseconds
    pub times: [Option<f32>; 6],
    /// `env_level0` to `env_level5` from 0 to 1
    pub levels: [Option<f32>; 6],
}

/// The instruments by bank, drum bit and program, such as `_WM_patch`.
pub type Patches = HashMap<u16, PatchDef>;

/// The text of `WildMidi_GetError`
fn error(function: &str, line: u32, what: &str) -> String {
    format!("Error ({function}:{line}) {what} (Invalid argument)")
}

struct Reader<'a, 'b> {
    load: &'a mut Load<'b>,
    patches: Patches,
    bytes: usize,
}

pub fn read(path: &str, load: &mut Load) -> Result<Patches, String> {
    let mut reader = Reader {
        load,
        patches: Patches::new(),
        bytes: 0,
    };
    reader.file(path, None, 0)?;
    Ok(reader.patches)
}

impl Reader<'_, '_> {
    /// `load_config`. A file that cannot be read sets no message.
    fn file(&mut self, path: &str, folder: Option<&str>, depth: u32) -> Result<(), String> {
        if depth > MAX_DEPTH || self.bytes > MAX_BYTES {
            return Err(String::new());
        }
        let text = (self.load)(path).ok_or_else(String::new)?;
        self.bytes = self.bytes.saturating_add(text.len() + 1);
        let mut folder = match folder {
            Some(folder) => Some(folder.to_owned()),
            None => path.rfind('/').map(|end| path[..=end].to_owned()),
        };
        // Bank and drum set are only those of this file
        let mut patch = 0u16;
        for line in text.split(|&byte| byte == b'\r' || byte == b'\n') {
            let line = line.split(|&byte| byte == 0).next().unwrap_or_default();
            let tokens = tokenize(line);
            let Some(first) = tokens.first() else {
                continue;
            };
            let name = tokens.get(1).map(|name| String::from_utf8_lossy(name));
            let number = tokens.get(1).filter(|name| starts_with_digit(name));
            let full = |name: &str| match &folder {
                Some(folder) if !name.starts_with('/') => format!("{folder}{name}"),
                _ => name.to_owned(),
            };
            if first.eq_ignore_ascii_case(b"dir") {
                let Some(name) = name else {
                    return Err(error("load_config", 484, "(missing name in dir line)"));
                };
                let slash = if name.ends_with('/') { "" } else { "/" };
                folder = Some(format!("{name}{slash}"));
            } else if first.eq_ignore_ascii_case(b"source") {
                let Some(name) = name else {
                    return Err(error("load_config", 503, "(missing name in source line)"));
                };
                self.file(&full(&name), folder.as_deref(), depth + 1)?;
            } else if first.eq_ignore_ascii_case(b"soundfont") {
                if name.is_none() {
                    let what = "(missing name in soundfont line)";
                    return Err(error("load_config", 543, what));
                }
                // TinySoundFont is not ported
                return Err(error("load_config", 573, "(unable to load soundfont)"));
            } else if first.eq_ignore_ascii_case(b"bank") {
                let Some(number) = number else {
                    return Err(error("load_config", 590, "(syntax error in bank line)"));
                };
                patch = (atoi(number) as u16 & 0xff) << 8;
            } else if first.eq_ignore_ascii_case(b"drumset") {
                let Some(number) = number else {
                    return Err(error("load_config", 600, "(syntax error in drumset line)"));
                };
                patch = (atoi(number) as u16 & 0xff) << 8 | 0x80;
            } else if let Some((setting, line_number)) = reverb_setting(first) {
                // Reverb is off, but a wrong line still ends the reading
                if number.is_none() {
                    let what = format!("(syntax error in {setting} line)");
                    return Err(error("load_config", line_number, &what));
                }
            } else if starts_with_digit(first) {
                patch = (patch & 0xff80) | (atoi(first) as u16 & 0x7f);
                let Some(name) = name else {
                    return Err(error("load_config", 764, "(missing name in patch line)"));
                };
                let mut file = full(&name);
                let ending = file.rfind('.').map(|dot| &file[dot..]);
                if !ending.is_some_and(|ending| ending.eq_ignore_ascii_case(".pat")) {
                    file.push_str(".pat");
                }
                self.patches.insert(patch, definition(file, &tokens));
            }
        }
        Ok(())
    }
}

/// The reverb lines with the line of their message in the original
fn reverb_setting(token: &[u8]) -> Option<(&'static str, u32)> {
    let settings = [
        ("reverb_room_width", "reverb_room_width", 610),
        ("reverb_room_length", "reverb_room_length", 627),
        ("reverb_listener_posx", "reverb_listen_posx", 644),
        ("reverb_listener_posy", "reverb_listen_posy", 660),
    ];
    let found = settings
        .iter()
        .find(|(name, ..)| token.eq_ignore_ascii_case(name.as_bytes()))?;
    Some((found.1, found.2))
}

/// The options of an instrument line. The first two words are searched too.
fn definition(file: String, tokens: &[Vec<u8>]) -> PatchDef {
    let mut patch = PatchDef {
        file,
        ..PatchDef::default()
    };
    for token in tokens {
        let at = |index: usize| token.get(index).copied().unwrap_or(0);
        let starts = |start: &str| {
            let head = token.get(..start.len());
            head.is_some_and(|head| head.eq_ignore_ascii_case(start.as_bytes()))
        };
        let rest = |index: usize| token.get(index..).unwrap_or_default();
        if starts("note=") && at(5).is_ascii_digit() {
            patch.note = atoi(rest(5)) as u8;
        } else if starts("env_time") {
            if at(8).is_ascii_digit() && at(10).is_ascii_digit() && at(9) == b'=' {
                let value = atof(rest(10)) as f32;
                if let Some(time) = patch.times.get_mut(atoi(rest(8)) as usize) {
                    *time = (1.47..=45000.0).contains(&value).then_some(value);
                }
            }
        } else if starts("env_level") {
            if at(9).is_ascii_digit() && at(11).is_ascii_digit() && at(10) == b'=' {
                let value = atof(rest(11)) as f32;
                if let Some(level) = patch.levels.get_mut(atoi(rest(9)) as usize) {
                    *level = (0.0..=1.0).contains(&value).then_some(value);
                }
            }
        } else if token.eq_ignore_ascii_case(b"keep=loop") {
            patch.keep |= LOOP;
        } else if token.eq_ignore_ascii_case(b"keep=env") {
            patch.keep |= ENVELOPE;
        } else if token.eq_ignore_ascii_case(b"remove=sustain") {
            patch.remove |= SUSTAIN;
        } else if token.eq_ignore_ascii_case(b"remove=clamped") {
            patch.remove |= CLAMPED;
        }
    }
    patch
}

/// `WM_LC_Tokenize_Line`: words between blanks, quotes keep blanks, `#` begins a comment.
fn tokenize(line: &[u8]) -> Vec<Vec<u8>> {
    let mut tokens: Vec<Vec<u8>> = Vec::new();
    let (mut is_in_word, mut is_quoted) = (false, false);
    for &byte in line {
        if byte == b'#' && !is_quoted {
            break;
        }
        let is_blank = (byte == b' ' || byte == b'\t') && !is_quoted;
        if !is_blank && !is_in_word {
            tokens.push(Vec::new());
        }
        is_in_word = !is_blank;
        if byte == b'"' {
            is_quoted = !is_quoted;
        } else if !is_blank && let Some(word) = tokens.last_mut() {
            word.push(byte);
        }
    }
    tokens
}

fn starts_with_digit(word: &[u8]) -> bool {
    word.first().is_some_and(u8::is_ascii_digit)
}

/// `atoi` of the C library
fn atoi(text: &[u8]) -> i32 {
    let mut rest = text.trim_ascii_start();
    let is_negative = rest.first() == Some(&b'-');
    if matches!(rest.first(), Some(b'+' | b'-')) {
        rest = &rest[1..];
    }
    let digits = rest.iter().take_while(|byte| byte.is_ascii_digit());
    let value = digits.fold(0i64, |value, &digit| {
        let digit = i64::from(digit - b'0');
        value.saturating_mul(10).saturating_add(digit)
    });
    let value = if is_negative { -value } else { value };
    value as i32
}

/// `atof` of the C library, for a text that begins with a digit
fn atof(text: &[u8]) -> f64 {
    if let [b'0', b'x' | b'X', rest @ ..] = text
        && rest.first().is_some_and(u8::is_ascii_hexdigit)
    {
        return hexadecimal(rest);
    }
    let digits = |from: usize| {
        let rest = text.get(from..).unwrap_or_default();
        from + rest.iter().take_while(|byte| byte.is_ascii_digit()).count()
    };
    let mut end = digits(0);
    if text.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + sign);
        if exponent > end + 1 + sign {
            end = exponent;
        }
    }
    let number = std::str::from_utf8(&text[..end]).ok();
    number.and_then(|number| number.parse().ok()).unwrap_or(0.0)
}

fn hexadecimal(text: &[u8]) -> f64 {
    let mut value = 0.0;
    let mut scale = 0i32;
    let mut is_fraction = false;
    let mut end = 0;
    for &byte in text {
        match char::from(byte).to_digit(16) {
            Some(digit) => {
                value = value * 16.0 + f64::from(digit);
                scale -= if is_fraction { 4 } else { 0 };
            }
            None if byte == b'.' && !is_fraction => is_fraction = true,
            None => break,
        }
        end += 1;
    }
    if let Some([b'p' | b'P', exponent @ ..]) = text.get(end..) {
        scale = scale.saturating_add(atoi(exponent));
    }
    value * 2f64.powi(scale)
}
