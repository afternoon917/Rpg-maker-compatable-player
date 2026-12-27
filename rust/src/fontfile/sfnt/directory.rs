//! The list of tables in the file, and collections of several fonts (`sfnt_open_font`,
//! `sfnt_init_face` and `tt_face_load_font_dir`)

use super::read::{size_at, tag_at, u16_at, u32_at};
use crate::fontfile::truetype::Table;
use std::ops::Range;

/// Where a table is in the file
#[derive(Clone, Copy, Debug)]
struct Entry {
    tag: [u8; 4],
    start: usize,
    length: usize,
}

/// The tables of one font
#[derive(Clone, Debug)]
pub struct Directory {
    /// `format_tag`: `OTTO` for fonts with PostScript outlines
    pub format: [u8; 4],
    entries: Vec<Entry>,
}

/// `format_tag` of fonts with TrueType outlines
const TRUE_TYPE: [[u8; 4]; 5] = [
    [0, 1, 0, 0],
    [0, 2, 0, 0],
    *b"true",
    *b"\xa5kbd",
    *b"\xa5lst",
];

/// Tables with widths. FreeType accepts them cut off at the end of the file.
const WIDTHS: [&[u8; 4]; 4] = [b"hmtx", b"HMTX", b"vmtx", b"VMTX"];

/// `head` and `bhed` begin like this.
const HEADER_SIZE: usize = 54;

impl Directory {
    /// Gives also `num_faces`. `None` if FreeType refuses the file.
    pub fn open(file: &[u8], face: u32) -> Option<(Self, u32)> {
        let (starts, count) = fonts(file)?;
        if face >= count {
            return None;
        }
        let start = match starts {
            Some(starts) => size_at(file, starts + 4 * face as usize)?,
            None => 0,
        };
        let format = tag_at(file, start)?;
        let entries = entries(file, start, &format == b"OTTO")?;
        Some((Self { format, entries }, count))
    }

    pub fn is_true_type(&self) -> bool {
        TRUE_TYPE.contains(&self.format)
    }

    /// `tt_face_goto_table`: a table with the length 0 counts as missing.
    pub fn find<'a>(&self, file: &'a [u8], tag: &[u8; 4]) -> Table<'a> {
        let mut entries = self.entries.iter();
        let entry = entries.find(|entry| &entry.tag == tag && entry.length != 0);
        let table = entry.and_then(|entry| {
            let bytes = file.get(entry.start..)?;
            Some(Table {
                bytes,
                length: entry.length,
            })
        });
        table.unwrap_or_default()
    }

    /// Where a table is in the file
    pub fn range(&self, file: &[u8], tag: &[u8; 4]) -> Option<Range<usize>> {
        let table = self.find(file, tag);
        let start = file.len() - table.bytes.len();
        (!table.is_missing()).then_some(start..start + table.inside().len())
    }

    pub fn has(&self, tag: &[u8; 4]) -> bool {
        let mut entries = self.entries.iter();
        entries.any(|entry| &entry.tag == tag && entry.length != 0)
    }

    /// `tt_face_load_loca`: how many bytes there are from the start of `loca` to the next table
    pub fn space_of_loca(&self, file: &[u8]) -> usize {
        let mut entries = self.entries.iter();
        let loca = entries.find(|entry| &entry.tag == b"loca" && entry.length != 0);
        let Some(loca) = loca else {
            return 0;
        };
        let starts = self.entries.iter().map(|entry| entry.start);
        let next = starts.filter(|&start| start > loca.start).min();
        next.unwrap_or(file.len()) - loca.start
    }
}

/// `sfnt_open_font`: where the list of fonts of a collection is, and how many there are
fn fonts(file: &[u8]) -> Option<(Option<usize>, u32)> {
    let tag = tag_at(file, 0)?;
    if &tag != b"ttcf" {
        let is_known = &tag == b"OTTO" || TRUE_TYPE.contains(&tag);
        return is_known.then_some((None, 1));
    }
    let limit = file.len() / 32;
    let version = u32_at(file, 4)?;
    let mut count = size_at(file, 8)?;
    let mut list = 12;
    if count > limit {
        return None;
    }
    // Newer collections have a second list for more than 65,535 glyphs.
    if matches!(version >> 16, 1 | 2) && version & 0xffff != 0 {
        list += count * 4;
        if version >> 16 == 2 {
            list += 12;
        }
        count = size_at(file, list)?;
        list += 4;
    }
    let is_inside = list + count * 4 <= file.len();
    ((1..=limit).contains(&count) && is_inside).then_some((Some(list), count as u32))
}

/// `tt_face_load_font_dir`
fn entries(file: &[u8], start: usize, is_postscript: bool) -> Option<Vec<Entry>> {
    let list = file.get(start..)?.get(12..)?;
    let mut count = usize::from(u16_at(file, start + 4)?);
    if !is_postscript {
        count = checked_count(file, list, count)?;
    }
    let mut entries: Vec<Entry> = Vec::new();
    for entry in list.get(..count * 16)?.chunks_exact(16) {
        let Some(entry) = read(entry, file.len()) else {
            continue;
        };
        if entries.iter().all(|other| other.tag != entry.tag) {
            entries.push(entry);
        }
    }
    (!entries.is_empty()).then_some(entries)
}

/// `check_table_dir`: how many entries can be read. `None` if the font lacks its header.
fn checked_count(file: &[u8], list: &[u8], count: usize) -> Option<usize> {
    let count = count.min(list.len() / 16);
    let (mut has_header, mut has_sing, mut has_meta) = (false, false, false);
    for entry in list.chunks_exact(16).take(count) {
        let Some(entry) = read(entry, file.len()) else {
            continue;
        };
        match &entry.tag {
            b"head" | b"bhed" => {
                if entry.length < HEADER_SIZE {
                    return None;
                }
                has_header = true;
            }
            b"SING" => has_sing = true,
            b"META" => has_meta = true,
            _ => (),
        }
    }
    (has_header || (has_sing && has_meta)).then_some(count)
}

/// `None` for a table that is not inside of the file. FreeType then goes on without it.
fn read(entry: &[u8], file_size: usize) -> Option<Entry> {
    let tag = tag_at(entry, 0)?;
    let start = size_at(entry, 8)?;
    let mut length = size_at(entry, 12)?;
    let rest = file_size.checked_sub(start)?;
    if length > rest {
        if !WIDTHS.contains(&&tag) {
            return None;
        }
        length = rest & !3;
    }
    Some(Entry { tag, start, length })
}
