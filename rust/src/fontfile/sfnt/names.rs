//! The name of the font family (`tt_face_load_name` and `tt_face_get_name`)

use super::read::u16_at;
use crate::fontfile::truetype::Table;

const WINDOWS: u16 = 3;
const MACINTOSH: u16 = 1;

struct Record<'a> {
    platform: u16,
    encoding: u16,
    language: u16,
    name: u16,
    text: &'a [u8],
}

/// `family_name`, or nothing. `is_wws`: the font says in `OS/2` that its usual family name only
/// has members that differ in weight, width and slope.
pub fn family_name(table: &Table, is_wws: bool) -> String {
    let records = records(table).unwrap_or_default();
    let kinds: &[u16] = if is_wws { &[16, 1] } else { &[21, 16, 1] };
    let mut names = kinds.iter().filter_map(|&kind| find(&records, kind));
    names.next().unwrap_or_default()
}

/// `tt_face_load_name`: the names that are inside of the table
fn records<'a>(table: &Table<'a>) -> Option<Vec<Record<'a>>> {
    if table.is_missing() {
        return None;
    }
    let bytes = table.bytes;
    let count = usize::from(u16_at(bytes, 2)?);
    let storage = usize::from(u16_at(bytes, 4)?);
    let mut start = 6 + 12 * count;
    if start > table.length {
        return None;
    }
    let text = |start: usize, entry: &[u8]| {
        let length = usize::from(u16_at(entry, 0)?);
        let first = storage + usize::from(u16_at(entry, 2)?);
        let is_inside = first >= start && first + length <= table.length;
        bytes
            .get(first..first + length)
            .filter(|_| is_inside && length != 0)
    };
    let list = bytes.get(6..start)?;
    // Languages with a name instead of a number
    let mut languages: &[u8] = &[];
    let has_languages = u16_at(bytes, 0)? == 1;
    if has_languages {
        let count = usize::from(u16_at(bytes, start)?);
        languages = bytes.get(start + 2..start + 2 + count * 4)?;
        start += 2 + 4 * count;
    }
    let is_known = |language: u16| {
        let Some(language) = language.checked_sub(0x8000).filter(|_| has_languages) else {
            return true;
        };
        let entry = languages.chunks_exact(4).nth(language.into());
        entry.and_then(|entry| text(start, entry)).is_some()
    };
    let read = |entry: &[u8]| {
        Some(Record {
            platform: u16_at(entry, 0)?,
            encoding: u16_at(entry, 2)?,
            language: u16_at(entry, 4).filter(|&language| is_known(language))?,
            name: u16_at(entry, 6)?,
            text: text(start, &entry[8..])?,
        })
    };
    Some(list.chunks_exact(12).filter_map(read).collect())
}

/// `tt_face_get_name`: the English one if there is one. A character that is not in ASCII becomes
/// a question mark.
fn find(records: &[Record], name: u16) -> Option<String> {
    let is_english = |record: &Record| record.language & 0x3ff == 9;
    let (mut unicode, mut apple_english, mut apple_roman) = (None, None, None);
    let mut windows: Option<&Record> = None;
    for record in records.iter().filter(|record| record.name == name) {
        match record.platform {
            0 | 2 => unicode = Some(record),
            MACINTOSH if record.language == 0 => apple_english = Some(record),
            MACINTOSH if record.encoding == 0 => apple_roman = Some(record),
            WINDOWS if windows.is_none() || is_english(record) => {
                if matches!(record.encoding, 0 | 1 | 10) {
                    windows = Some(record);
                }
            }
            _ => (),
        }
    }
    let apple = apple_english.or(apple_roman);
    let windows = windows.filter(|record| apple.is_none() || is_english(record));
    if let Some(record) = windows {
        Some(from_utf16(record.text))
    } else if let Some(record) = apple {
        let codes = record.text.iter().map(|&code| u16::from(code));
        Some(to_ascii(codes))
    } else {
        unicode.map(|record| from_utf16(record.text))
    }
}

/// `tt_name_ascii_from_utf16`
fn from_utf16(text: &[u8]) -> String {
    let codes = text.chunks_exact(2);
    to_ascii(codes.map(|code| u16::from_be_bytes([code[0], code[1]])))
}

fn to_ascii(codes: impl Iterator<Item = u16>) -> String {
    let known = |code: u16| match code {
        32..=127 => char::from(code as u8),
        _ => '?',
    };
    codes.take_while(|&code| code != 0).map(known).collect()
}
