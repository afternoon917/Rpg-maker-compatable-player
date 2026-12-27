//! PostScript outlines, part 1: reads the tables `CFF ` and `CFF2` to find out if FreeType
//! accepts them (`cffload.c`, `cffparse.c`), and what the glyphs are called

use super::glyph_names::NameMap;
use super::read::{size_at, u8_at, u16_at};
use crate::fontfile::truetype::Table;
use skrifa::GlyphId;
use skrifa::raw::ps::cff::charset::Charset;
use skrifa::raw::ps::{PredefinedEncoding, Sid};
use std::ops::Range;

/// `CFF_MAX_CID_FONTS`
const MAX_PARTS: usize = 256;

/// The table, after `cff_font_load`
pub struct Cff<'a> {
    /// `num_glyphs`
    pub glyph_count: u32,
    /// `charset.sids`: the number of the name of each glyph. Empty in `CFF2`.
    names: Vec<u16>,
    /// `encoding.codes`
    codes: Vec<u16>,
    strings: Index<'a>,
    pub programs: Programs,
}

/// What [`PostScript`](super::postscript::PostScript) needs because the crate that runs the
/// programs of the glyphs would do it in another way. Positions count from the start of the table.
#[derive(Clone, Debug)]
pub struct Programs {
    pub is_cff2: bool,
    /// Where the second byte of the operator `FontMatrix` is, for a font with only one part
    pub matrix: Option<usize>,
    /// The offsets of `charstrings_index`
    offsets: Range<usize>,
    offset_size: usize,
    count: usize,
}

impl Programs {
    /// If the glyph has a program without content, for example because its end is before its
    /// start. FreeType then draws nothing.
    pub fn is_empty(&self, table: &[u8], glyph: u32) -> bool {
        let index = Index {
            count: self.count,
            offset_size: self.offset_size,
            offsets: table.get(self.offsets.clone()).unwrap_or_default(),
            ..Index::default()
        };
        index
            .range(glyph as usize)
            .is_some_and(|range| range.is_empty())
    }
}

impl<'a> Cff<'a> {
    /// `None` if FreeType refuses the font. `data` goes from the start of the table to the end
    /// of the file, like everything that FreeType reads.
    pub fn read(table: &Table<'a>, is_cff2: bool) -> Option<Self> {
        let data = table.bytes;
        let header_size = usize::from(u8_at(data, 2)?);
        let (minimum, offset_size) = if is_cff2 {
            (5, 0)
        } else {
            (4, u8_at(data, 3)?)
        };
        if u8_at(data, 0)? != 1 + u8::from(is_cff2) || header_size < minimum || offset_size > 4 {
            return None;
        }
        let mut reader = Reader {
            data,
            at: header_size,
            is_cff2,
        };
        let (top, strings);
        let mut top_start = header_size;
        if is_cff2 {
            let length = usize::from(u16_at(data, 3)?);
            top = data.get(header_size..header_size + length)?;
            strings = Index::default();
            reader.at += length;
        } else {
            let names = reader.index()?;
            let dictionaries = reader.index()?;
            strings = reader.index()?;
            // More than one font is only for files without other tables.
            if names.count > dictionaries.count.min(1) {
                return None;
            }
            top = dictionaries.get(0)?;
            let start = dictionaries.range(0)?.start;
            top_start = data.len() - dictionaries.data.len() + start;
        }
        reader.index()?;
        let kind = Kind {
            is_private: false,
            is_cff2,
        };
        let top = Dictionary::read(top, kind, &[])?;
        let is_cid = top.registry != 0xffff;
        if !is_cid {
            reader.check_private(&top, &[])?;
        }

        let glyphs = reader.index_at(top.char_strings)?;
        if is_cid || is_cff2 {
            let regions = if top.variations != 0 {
                reader.regions(top.variations)?
            } else {
                Vec::new()
            };
            let parts = reader.index_at(top.parts)?;
            // Sic: too many of them are no error, but then none is used.
            if parts.count <= MAX_PARTS {
                for part in 0..parts.count {
                    let part = Dictionary::read(parts.get(part)?, kind, &[])?;
                    if part.registry == 0xffff {
                        reader.check_private(&part, &regions)?;
                    }
                }
                if !is_cff2 || parts.count > 1 {
                    reader.check_selection(top.selection, glyphs.count)?;
                }
            }
        }
        if top.char_strings == 0 {
            return None;
        }

        let mut cff = Self {
            glyph_count: u32::try_from(glyphs.count).ok()?,
            names: Vec::new(),
            codes: Vec::new(),
            strings,
            programs: Programs {
                is_cff2,
                matrix: top.matrix.filter(|_| !is_cid).map(|at| top_start + at),
                offsets: glyphs.place..glyphs.place + glyphs.offsets.len(),
                offset_size: glyphs.offset_size,
                count: glyphs.count,
            },
        };
        if !is_cff2 && glyphs.count > 0 {
            cff.names = reader.charset(top.charset, glyphs.count)?;
            if !is_cid {
                cff.codes = reader.encoding(top.encoding, &cff.names)?;
            }
        }
        Some(cff)
    }

    /// `cff_cmap_unicode_init`
    pub fn name_map(&self) -> Option<NameMap> {
        let strings = self.strings.texts();
        // `cff_index_get_sid_string`
        let names = self.names.iter().map(|&name| match name {
            0xffff => None,
            _ => match Sid::new(name).resolve_standard() {
                Ok(name) => Some(name),
                Err(index) => strings.get(index).copied(),
            },
        });
        NameMap::new(names)
    }

    /// The glyphs of the first 256 characters, in an order of the font itself
    pub fn into_codes(self) -> Vec<u16> {
        self.codes
    }
}

/// `CFF_IndexRec`: a list of byte strings
#[derive(Clone, Copy, Default)]
struct Index<'a> {
    count: usize,
    offset_size: usize,
    /// `count + 1` positions, which count from 1
    offsets: &'a [u8],
    /// Where they are in the table
    place: usize,
    /// From the first string to the end of the file
    data: &'a [u8],
    /// `data_size`
    size: usize,
}

impl<'a> Index<'a> {
    fn offset(&self, index: usize) -> usize {
        let mut bytes = self.offsets.chunks_exact(self.offset_size.max(1));
        let bytes = bytes.nth(index).unwrap_or_default();
        bytes
            .iter()
            .fold(0, |offset, &byte| offset << 8 | usize::from(byte))
    }

    /// `cff_index_access_element`
    fn get(&self, index: usize) -> Option<&'a [u8]> {
        let Range { start, end } = self.range(index)?;
        let bytes = self.data.get(start..end.min(self.data.len()));
        Some(bytes.unwrap_or_default())
    }

    fn range(&self, index: usize) -> Option<Range<usize>> {
        if index >= self.count {
            return None;
        }
        let start = self.offset(index);
        let mut ends = (index + 1..=self.count).map(|index| self.offset(index));
        let end = ends.find(|&end| end != 0).unwrap_or(0);
        if start == 0 || end <= start {
            return Some(0..0);
        }
        Some(start - 1..end - 1)
    }

    /// `cff_index_get_pointers`: all strings, up to the first zero in them
    fn texts(&self) -> Vec<&'a [u8]> {
        let mut texts = Vec::with_capacity(self.count);
        let mut start = 0;
        for index in 1..=self.count {
            // Sic: 0 is a very large number after the subtraction.
            let end = self.offset(index).wrapping_sub(1).min(self.size).max(start);
            texts.push(self.data.get(start..end).unwrap_or_default());
            start = end;
        }
        // Sic: a string without letters has no end, so the next one counts.
        let mut next: &[u8] = &[];
        for text in texts.iter_mut().rev() {
            if text.is_empty() {
                *text = next;
            }
            let end = text.iter().position(|&letter| letter == 0);
            next = *text;
            *text = &text[..end.unwrap_or(text.len())];
        }
        texts
    }
}

#[derive(Clone, Copy)]
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    is_cff2: bool,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        self.at += 1;
        u8_at(self.data, self.at - 1)
    }

    fn short(&mut self) -> Option<u16> {
        self.at += 2;
        u16_at(self.data, self.at - 2)
    }

    fn at(&self, offset: i64) -> Option<Self> {
        let at = usize::try_from(offset).ok()?;
        (at <= self.data.len()).then_some(Self { at, ..*self })
    }

    fn index_at(&self, offset: i64) -> Option<Index<'a>> {
        self.at(offset)?.index()
    }

    /// `cff_index_init`
    fn index(&mut self) -> Option<Index<'a>> {
        let count = if self.is_cff2 {
            self.at += 4;
            size_at(self.data, self.at - 4)?
        } else {
            self.short()?.into()
        };
        if count == 0 {
            return Some(Index::default());
        }
        let offset_size = usize::from(self.byte()?);
        if !(1..=4).contains(&offset_size) {
            return None;
        }
        // Sic: the number of offsets has 32 bits.
        let count_of_offsets = (count as u32).wrapping_add(1) as usize;
        let rest = self.data.get(self.at..)?;
        let (offsets, data) = rest.split_at_checked(count_of_offsets.checked_mul(offset_size)?)?;
        let mut index = Index {
            count,
            offset_size,
            offsets,
            place: self.at,
            data,
            size: 0,
        };
        index.size = index.offset(count).checked_sub(1)?;
        if index.size > data.len() {
            return None;
        }
        self.at = self.data.len() - data.len() + index.size;
        Some(index)
    }

    /// `cff_load_private_dict`, and what `cff_subfont_load` does after it
    fn check_private(&self, dictionary: &Dictionary, regions: &[usize]) -> Option<()> {
        let (size, offset) = dictionary.private;
        if size == 0 || offset == 0 {
            return Some(());
        }
        let start = usize::try_from(offset).ok()?;
        let bytes = self.data.get(start..)?.get(..usize::try_from(size).ok()?)?;
        let kind = Kind {
            is_private: true,
            is_cff2: self.is_cff2,
        };
        let private = Dictionary::read(bytes, kind, regions)?;
        if private.subroutines != 0 {
            self.index_at(offset + private.subroutines)?;
        }
        Some(())
    }

    /// `CFF_Load_FD_Select`
    fn check_selection(&self, offset: i64, glyphs: usize) -> Option<()> {
        let mut reader = self.at(offset)?;
        let size = match reader.byte()? {
            0 => glyphs,
            3 => match usize::from(reader.short()?) {
                0 => return None,
                ranges => ranges * 3 + 2,
            },
            _ => return None,
        };
        self.data.get(reader.at..reader.at + size).map(|_| ())
    }

    /// `cff_vstore_load`: how many regions each list of changes has
    fn regions(&self, offset: i64) -> Option<Vec<usize>> {
        let mut reader = self.at(offset + 2)?;
        let start = reader.at;
        if reader.short()? != 1 {
            return None;
        }
        let regions = size_at(self.data, reader.at)?;
        reader.at += 4;
        let count = usize::from(reader.short()?);
        let lists = self.data.get(reader.at..reader.at + 4 * count)?;
        let mut reader = Self {
            at: start.checked_add(regions)?,
            ..*self
        };
        let axes = usize::from(reader.short()?);
        let regions = usize::from(reader.short()?);
        // Two numbers with 16 bits and the 6 can be too large for 32 bits.
        let size = (regions * axes).checked_mul(6)?;
        self.data.get(reader.at..)?.get(..size)?;
        let count = |list: &[u8]| {
            let at = (start + 4).checked_add(size_at(list, 0)?)?;
            let list = self.data.get(at..)?;
            let count = usize::from(u16_at(list, 0)?);
            let list = list.get(2..2 + 2 * count)?;
            let mut indices = list.chunks_exact(2).filter_map(|index| u16_at(index, 0));
            // A list with a region that does not exist can only not be used.
            let is_good = indices.all(|index| usize::from(index) < regions);
            Some(if is_good { count } else { usize::MAX })
        };
        lists.chunks_exact(4).map(count).collect()
    }

    /// `cff_charset_load`
    fn charset(&self, offset: i64, glyphs: usize) -> Option<Vec<u16>> {
        if (0..=2).contains(&offset) {
            let limit = [229, 166, 87][offset as usize];
            let known = Charset::new(self.data.into(), offset as usize, glyphs as u32)?;
            let names = (0..glyphs as u32).map(|glyph| known.string_id(GlyphId::new(glyph)));
            let names = names.map(|name| name.map_or(0, Sid::to_u16));
            return (glyphs <= limit).then(|| names.collect());
        }
        let mut reader = self.at(offset)?;
        let format = reader.byte()?;
        let mut names = vec![0];
        while names.len() < glyphs {
            let first = reader.short()?;
            let more = match format {
                0 => 0,
                1 => reader.byte()?.into(),
                2 => reader.short()?,
                _ => return None,
            };
            let range = first..=first.saturating_add(more);
            names.extend(range.take(glyphs - names.len()));
        }
        (format <= 2).then_some(names)
    }

    /// `cff_encoding_load`
    fn encoding(&self, offset: i64, names: &[u16]) -> Option<Vec<u16>> {
        // `cff_charset_compute_cids`: the first glyph with a name counts.
        let mut glyph_of = vec![0; 0x10000];
        for (glyph, &name) in names.iter().enumerate().rev() {
            glyph_of[usize::from(name)] = glyph as u16;
        }
        let mut codes = vec![0; 256];
        if (0..=1).contains(&offset) {
            let known = [PredefinedEncoding::Standard, PredefinedEncoding::Expert];
            let names = (0..=255).filter_map(|code| known[offset as usize].sid(code));
            return Some(
                names
                    .map(|name| glyph_of[usize::from(name.to_u16())])
                    .collect(),
            );
        }
        let mut reader = self.at(offset)?;
        let format = reader.byte()?;
        let count = reader.byte()?;
        let mut glyph = 1;
        for _ in 0..count {
            let first = usize::from(reader.byte()?);
            let more = match format & 0x7f {
                0 => 0,
                1 => usize::from(reader.byte()?),
                _ => return None,
            };
            for code in first..=first + more {
                if glyph < names.len()
                    && let Some(place) = codes.get_mut(code)
                {
                    *place = glyph as u16;
                }
                glyph += 1;
            }
        }
        if format & 0x7f > 1 {
            return None;
        }
        if format & 0x80 != 0 {
            for _ in 0..reader.byte()? {
                let code = usize::from(reader.byte()?);
                let name = usize::from(reader.short()?);
                if names.iter().any(|&other| usize::from(other) == name) {
                    codes[code] = glyph_of[name];
                }
            }
        }
        Some(codes)
    }
}

/// `CFF_FontRecDictRec` and `CFF_PrivateRec`, as far as they decide if a font is accepted. All
/// positions count from the start of the table.
struct Dictionary {
    charset: i64,
    encoding: i64,
    char_strings: i64,
    /// Size and position
    private: (i64, i64),
    /// `cid_registry`: 0xffff if the glyphs have names
    registry: u32,
    /// `cid_fd_array_offset`, `cid_fd_select_offset`: fonts with several parts, and to which
    /// one a glyph belongs
    parts: i64,
    selection: i64,
    /// `vstore_offset`
    variations: i64,
    /// `local_subrs_offset`: counts from the start of this dictionary
    subroutines: i64,
    /// Where the second byte of the operator `FontMatrix` is, from the start of this dictionary
    matrix: Option<usize>,
}

/// Which operators a dictionary can have
#[derive(Clone, Copy)]
struct Kind {
    /// `CFF_CODE_PRIVATE`
    is_private: bool,
    is_cff2: bool,
}

impl Dictionary {
    /// `cff_parser_run`. The operands come before their operator. `regions` is only for the
    /// variable fonts of `CFF2`.
    fn read(bytes: &[u8], kind: Kind, regions: &[usize]) -> Option<Self> {
        let Kind {
            is_private,
            is_cff2,
        } = kind;
        // `CFF_MAX_STACK_DEPTH`, `CFF2_DEFAULT_STACK`
        let limit = if is_cff2 { 513 } else { 96 } + usize::from(is_private);
        let mut found = Self {
            charset: 0,
            encoding: 0,
            char_strings: 0,
            private: (0, 0),
            registry: 0xffff,
            parts: 0,
            selection: 0,
            variations: 0,
            subroutines: 0,
            matrix: None,
        };
        let mut stack: Vec<i64> = Vec::new();
        let mut list = 0;
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            if stack.len() >= limit {
                return None;
            }
            if byte >= 27 && byte != 31 && byte != 255 {
                let (number, size) = number(&bytes[at..]);
                stack.push(number);
                at += size;
                continue;
            }
            let mut operator = u16::from(byte);
            at += 1;
            if byte == 12 {
                operator = 0x100 | u16::from(*bytes.get(at)?);
                at += 1;
            }
            let first = stack.first().copied();
            match (operator, is_private, is_cff2) {
                (5, false, false) if stack.len() < 4 => return None,
                (0x107, false, _) if stack.len() < 6 => return None,
                (0x107, false, _) => found.matrix = Some(at - 1),
                (15, false, false) => found.charset = first?,
                (16, false, false) => found.encoding = first?,
                (17, false, _) => found.char_strings = first?,
                (18, false, _) => {
                    found.private = (first?, *stack.get(1)?);
                    if found.private.0 < 0 || found.private.1 < 0 {
                        return None;
                    }
                }
                // `cff_parse_multiple_master`
                (0x118, false, false) => {
                    if stack.len() < 5 || !(2..=16).contains(&first?) {
                        return None;
                    }
                }
                (0x11e, false, false) => {
                    stack.get(2)?;
                    found.registry = first? as u32;
                }
                (0x124, false, _) => found.parts = first?,
                (0x125, false, _) => found.selection = first?,
                (24, false, true) => found.variations = first?,
                (19, true, _) => found.subroutines = first?,
                (22, true, true) => list = usize::try_from(first?).ok()?,
                (23, true, true) => {
                    // `cff_parse_blend`: all changes are 0.
                    let count = usize::try_from(stack.pop()?).ok()?;
                    let all = count.checked_mul(regions.get(list)?.checked_add(1)?)?;
                    let start = stack.len().checked_sub(all)?;
                    stack.truncate(start + count);
                    continue;
                }
                _ if needs_operand(operator, kind) => _ = first?,
                _ => (),
            }
            stack.clear();
        }
        Some(found)
    }
}

/// The operators of `cfftoken.h` that nothing else is done with
fn needs_operand(operator: u16, kind: Kind) -> bool {
    let Kind {
        is_private,
        is_cff2,
    } = kind;
    match operator {
        0x109..=0x10b | 10 | 11 | 0x111 | 0x112 => is_private,
        0x10e..=0x113 | 20 | 21 if is_private => !is_cff2,
        0..=4 | 13 | 0x100..=0x106 | 0x108 | 0x114 | 0x115 | 0x11f..=0x123 | 0x126 => {
            !is_private && !is_cff2
        }
        25 => !is_private && is_cff2,
        _ => false,
    }
}

/// `cff_parse_num`: gives also how many bytes it has. A number that is cut off counts as 0.
fn number(bytes: &[u8]) -> (i64, usize) {
    let byte = |at: usize| bytes.get(at).copied().map(i64::from);
    let first = byte(0).unwrap_or(0);
    let short = |sign: i64, base: i64| {
        let low = byte(1).map(|low| sign * ((first - base) * 256 + low + 108));
        (low.unwrap_or(0), 2)
    };
    match first {
        28 => (u16_at(bytes, 1).map_or(0, |value| (value as i16).into()), 3),
        29 => (super::read::u32_at(bytes, 1).map_or(0, i64::from), 5),
        30 => real(bytes),
        ..247 => (first - 139, 1),
        247..251 => short(1, 247),
        _ => short(-1, 251),
    }
}

/// `cff_parse_real`, without the digits after the point. No font has such a number where a whole
/// one is expected.
fn real(bytes: &[u8]) -> (i64, usize) {
    let mut text = String::new();
    let mut size = 1;
    'bytes: for byte in &bytes[1..] {
        size += 1;
        for digit in [byte >> 4, byte & 15] {
            match digit {
                0..=9 => text.push(char::from(b'0' + digit)),
                10 => text.push('.'),
                11 => text.push('e'),
                12 => text.push_str("e-"),
                14 => text.push('-'),
                15 => break 'bytes,
                _ => (),
            }
        }
    }
    let value = text.parse().unwrap_or(0.0f64);
    (value.clamp(-32768.0, 32767.0).floor() as i64, size)
}
