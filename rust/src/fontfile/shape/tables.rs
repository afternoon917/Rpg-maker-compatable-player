//! The tables of a font file, as HarfBuzz finds them

use super::FileBytes;
use harfrust::Script;
use std::ops::Range;

/// What this module has to know of the tables of a font
pub struct Layout {
    /// `OS2::get_font_page`: where a font for symbols has its Arabic letters
    pub font_page: u16,
    /// The font says for no script where accents go, so HarfBuzz places them by their outlines
    is_without_anchors: bool,
    /// The same, but the font has a table for this, only not for Hebrew
    is_without_hebrew_anchors: bool,
}

impl Layout {
    pub fn new(file: &[u8], index: u32) -> Self {
        let table = |tag| find_table(file, index, tag).map(|range| &file[range]);
        let os2 = table(b"OS/2").unwrap_or_default();
        let gpos = table(b"GPOS");
        let has_others = table(b"kerx").is_some() || table(b"kern").is_some_and(has_cross_stream);
        Self {
            font_page: match (u16_at(os2, 0), u16_at(os2, 62)) {
                (Some(0), Some(selection)) => selection & 0xFF00,
                _ => 0,
            },
            is_without_anchors: gpos.is_none() && !has_others,
            is_without_hebrew_anchors: !has_others
                && gpos.is_none_or(|gpos| !has_script(gpos, b"hebr")),
        }
    }

    /// `fallback_mark_positioning` of `hb_ot_shape_planner_t::compile`, as far as it depends on
    /// the font
    pub fn is_accent_fallback(&self, script: Option<Script>) -> bool {
        match script {
            Some(Script::HEBREW) => self.is_without_hebrew_anchors,
            _ => self.is_without_anchors,
        }
    }
}

/// Whether `ScriptList` of the table `GPOS` has the script
fn has_script(gpos: &[u8], tag: &[u8; 4]) -> bool {
    let scripts = u16_at(gpos, 4).and_then(|offset| gpos.get(usize::from(offset)..));
    let scripts = scripts.unwrap_or_default();
    let count = usize::from(u16_at(scripts, 0).unwrap_or(0));
    let records = scripts.get(2..).unwrap_or_default().chunks_exact(6);
    records.take(count).any(|record| record.starts_with(tag))
}

/// `hb_ot_layout_has_cross_kerning`: whether the table `kern` moves glyphs up or down
fn has_cross_stream(kern: &[u8]) -> bool {
    let is_apple = u16_at(kern, 0) == Some(1);
    let (count, mut at) = match is_apple {
        true => (u32_at(kern, 4), 8),
        false => (u16_at(kern, 2).map(u32::from), 4),
    };
    for _ in 0..count.unwrap_or(0) {
        let (length, flag) = match is_apple {
            true => (u32_at(kern, at), kern.get(at + 4).map(|flags| flags & 0x40)),
            false => {
                let flag = kern.get(at + 5).map(|flags| flags & 4);
                (u16_at(kern, at + 2).map(u32::from), flag)
            }
        };
        let (Some(length @ 1..), Some(flag)) = (length, flag) else {
            break;
        };
        if flag != 0 {
            return true;
        }
        match at.checked_add(length as usize) {
            Some(next) if next < kern.len() => at = next,
            _ => break,
        }
    }
    false
}

/// `mortmorx::sanitize`: whether the parts of the table `mort` or `morx` lie within it. HarfBuzz
/// takes `GSUB` otherwise. Some Japanese fonts (`ume-tgs4.ttf`) have something else there.
fn has_whole_chains(table: &[u8], is_extended: bool) -> bool {
    let number = |at: usize| match is_extended {
        true => u32_at(table, at),
        false => u16_at(table, at).map(u32::from),
    };
    let size = if is_extended { 4 } else { 2 };
    let end = |start: usize, length: u32, least: usize| {
        let end = start.checked_add(length as usize)?;
        (length as usize >= least && end <= table.len()).then_some(end)
    };
    // The end of the chain that starts at `chain`
    let check = |chain: usize| {
        let head = 8 + 2 * size;
        let chain_end = end(chain, u32_at(table, chain + 4)?, head)?;
        let (features, subtables) = (number(chain + 8)?, number(chain + 8 + size)?);
        let mut at = (features as usize).checked_mul(12)?;
        at = at.checked_add(chain + head)?;
        for _ in 0..subtables {
            at = end(at, number(at)?, 4 + 2 * size)?;
        }
        Some(chain_end)
    };
    let mut chains = 0..u32_at(table, 4).unwrap_or(0);
    let is_known = u16_at(table, 0).is_some_and(|version| version != 0);
    is_known && chains.try_fold(8, |at, _| check(at)).is_some()
}

/// A table of a file
pub struct FilePart(FileBytes, Range<usize>);

impl AsRef<[u8]> for FilePart {
    fn as_ref(&self) -> &[u8] {
        (*self.0).as_ref().get(self.1.clone()).unwrap_or_default()
    }
}

/// `hb_face_reference_table`, without those that HarfBuzz refuses as damaged
pub fn table(file: FileBytes, index: u32, tag: &[u8; 4]) -> Option<FilePart> {
    let bytes = (*file).as_ref();
    let range = find_table(bytes, index, tag)?;
    let part = &bytes[range.clone()];
    let is_whole = match tag {
        b"mort" => has_whole_chains(part, false),
        b"morx" => has_whole_chains(part, true),
        _ => true,
    };
    is_whole.then(|| FilePart(file.clone(), range))
}

/// `_hb_face_for_data_reference_table`: where the table is. One that goes on behind the end of the
/// file ends there.
fn find_table(file: &[u8], index: u32, tag: &[u8; 4]) -> Option<Range<usize>> {
    let records = directory(file, index)?;
    let (records, _) = records.as_chunks::<16>();
    // `find_table_index`
    let record = match records.len() < 16 {
        true => records.iter().find(|record| record.starts_with(tag))?,
        false => {
            let found = records.binary_search_by(|record| record[..4].cmp(tag));
            records.get(found.ok()?)?
        }
    };
    let start = u32_at(record, 8)? as usize;
    let length = u32_at(record, 12)? as usize;
    let end = start.saturating_add(length).min(file.len());
    (start < end).then_some(start..end)
}

/// The list of tables, 16 bytes for each: `OpenTypeFontFile::get_face` after `sanitize`
fn directory(file: &[u8], index: u32) -> Option<&[u8]> {
    let start = match file.get(..4)? {
        b"OTTO" | b"true" | b"typ1" | [0, 1, 0, 0] => 0,
        // A collection
        b"ttcf" if matches!(u16_at(file, 4)?, 1 | 2) => {
            let place = (index as usize).checked_mul(4)?.checked_add(12)?;
            let is_there = index < u32_at(file, 8)?;
            is_there.then_some(())?;
            u32_at(file, place)? as usize
        }
        _ => return None,
    };
    let font = file.get(start..)?;
    let length = usize::from(u16_at(font, 4)?) * 16;
    font.get(12..12 + length)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_be_bytes(*bytes))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes))
}
