//! Which glyph belongs to a character: the table `cmap` (`ttcmap.c`), and the choice between
//! several maps in it (`ftobjs.c`)
//!
//! Not read are the formats and tables for more than 65,535 glyphs that were added to OpenType
//! in 2025 (format 15 and the table `DMAP`).

use super::glyph_names::NameMap;
use super::read::{size_at, u8_at, u16_at, u24_at, u32_at};

/// `FT_Encoding`, as far as the program makes a difference
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Unicode,
    Symbol,
    Other,
}

/// `FT_CMap`
struct Map {
    platform: u16,
    encoding: u16,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    /// Where the map begins in the table, and its format
    Table { start: usize, format: Format },
    /// Made of the names of the glyphs
    Names(NameMap),
    /// The encoding of a CFF font: glyphs for the first 256 characters
    Codes(Vec<u16>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    /// 0: one byte for each character
    Bytes,
    /// 2: for encodings with one or two bytes
    Mixed,
    /// 4: segments of the first 65,536 characters
    Segments(Order),
    /// 6 and 10: a list
    Trimmed,
    LongTrimmed,
    /// 8, 12 and 13: groups with consecutive glyphs, or with the same glyph
    MixedGroups,
    Groups,
    SameGlyph,
    /// 14: variants of characters. Not for `FT_Get_Char_Index`.
    Variants,
}

/// `TT_CMAP_FLAG_UNSORTED`, `TT_CMAP_FLAG_OVERLAPPING`: mistakes that need another search
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Good,
    Overlapping,
    Unsorted,
}

/// `face->charmaps` and `face->charmap`
pub struct CharacterMaps {
    maps: Vec<Map>,
    chosen: Option<usize>,
}

impl CharacterMaps {
    /// `tt_face_build_cmaps`: maps with mistakes are left out.
    pub fn read(cmap: &[u8]) -> Self {
        let count = u16_at(cmap, 2).unwrap_or(0);
        let entries = cmap.get(4..).unwrap_or_default().chunks_exact(8);
        let maps = entries.take(count.into()).filter_map(|entry| {
            let start = size_at(entry, 4).filter(|&start| start != 0)?;
            let format = Format::check(cmap.get(start..)?)?;
            Some(Map {
                platform: u16_at(entry, 0)?,
                encoding: u16_at(entry, 2)?,
                kind: Kind::Table { start, format },
            })
        });
        let maps = maps.collect();
        Self { maps, chosen: None }
    }

    pub fn has(&self, encoding: Encoding) -> bool {
        self.maps.iter().any(|map| map.encoding() == encoding)
    }

    /// `cff_face_init` looks for one of these before it uses the names of the glyphs.
    pub fn has_unicode_platform(&self) -> bool {
        let mut maps = self.maps.iter();
        maps.any(|map| map.platform == 0 || (map.platform, map.encoding) == (3, 1))
    }

    /// Adds the map that `ps_unicodes_init` makes.
    pub fn add_names(&mut self, names: NameMap) {
        self.maps.push(Map {
            platform: 3,
            encoding: 1,
            kind: Kind::Names(names),
        });
    }

    /// Adds the encoding of a CFF font (`cff_cmap_encoding_class_rec`).
    pub fn add_codes(&mut self, codes: Vec<u16>) {
        self.maps.push(Map {
            platform: 7,
            encoding: 0,
            kind: Kind::Codes(codes),
        });
    }

    /// `FTFont::Create`: the map for Unicode, or else the first
    pub fn choose_for_drawing(&mut self) {
        let first = self.maps.first().filter(|map| !map.has_variants());
        self.chosen = self.unicode().or(first.map(|_| 0));
    }

    /// `hb_ft_font_set_funcs`: the first map for symbols, or else the one for Unicode
    pub fn choose_for_shaping(&mut self) {
        let mut maps = self.maps.iter();
        let symbols = maps.position(|map| map.encoding() == Encoding::Symbol);
        self.chosen = symbols.or_else(|| self.unicode());
    }

    /// `face->charmap->encoding`
    pub fn encoding(&self) -> Option<Encoding> {
        self.map().map(Map::encoding)
    }

    fn map(&self) -> Option<&Map> {
        self.maps.get(self.chosen?)
    }

    /// `find_unicode_charmap`: prefers maps with all characters, and later ones.
    fn unicode(&self) -> Option<usize> {
        let mut maps = self.maps.iter();
        let full = maps.rposition(|map| match (map.platform, map.encoding) {
            (3, 10) | (0, 4) => true,
            (0, 6) => map.format() == Some(Format::SameGlyph),
            _ => false,
        });
        let mut maps = self.maps.iter();
        full.or_else(|| {
            maps.rposition(|map| map.encoding() == Encoding::Unicode && !map.has_variants())
        })
    }

    /// `FT_Get_Char_Index`: 0 for a character that the font does not have
    pub fn glyph(&self, cmap: &[u8], code: u32, glyph_count: u32) -> u32 {
        let glyph = self.map().and_then(|map| map.find(cmap, code, glyph_count));
        glyph.filter(|&glyph| glyph < glyph_count).unwrap_or(0)
    }

    /// `FT_Face_GetCharVariantIndex`
    pub fn variant(&self, cmap: &[u8], code: u32, selector: u32, glyph_count: u32) -> u32 {
        let find = || {
            let map = self
                .map()
                .filter(|map| map.encoding() == Encoding::Unicode)?;
            let mut maps = self.maps.iter();
            let variants =
                maps.find(|map| (map.platform, map.encoding) == (0, 5) && map.has_variants())?;
            let Kind::Table { start, .. } = variants.kind else {
                return None;
            };
            match variant(cmap.get(start..)?, code, selector)? {
                Variant::Usual => map.find(cmap, code, glyph_count),
                Variant::Glyph(glyph) => Some(glyph),
            }
        };
        find().unwrap_or(0)
    }
}

impl Map {
    /// `sfnt_find_encoding`
    fn encoding(&self) -> Encoding {
        match (self.platform, self.encoding) {
            (0 | 2, _) | (3, 1 | 10) => Encoding::Unicode,
            (3, 0) => Encoding::Symbol,
            _ => Encoding::Other,
        }
    }

    fn format(&self) -> Option<Format> {
        match self.kind {
            Kind::Table { format, .. } => Some(format),
            Kind::Names(_) | Kind::Codes(_) => None,
        }
    }

    fn has_variants(&self) -> bool {
        self.format() == Some(Format::Variants)
    }

    /// `char_index`
    fn find(&self, cmap: &[u8], code: u32, glyph_count: u32) -> Option<u32> {
        match &self.kind {
            Kind::Table { start, format } => format.find(cmap.get(*start..)?, code, glyph_count),
            Kind::Names(names) => names.find(code),
            Kind::Codes(codes) => codes.get(code as usize).map(|&glyph| glyph.into()),
        }
    }
}

impl Format {
    /// `validate`. `map` goes from the start of the map to the end of the whole table.
    fn check(map: &[u8]) -> Option<Self> {
        let size = map.len();
        let short_length = || u16_at(map, 2).map(usize::from);
        match u16_at(map, 0)? {
            0 => {
                let length = short_length()?;
                (262..=size).contains(&length).then_some(Self::Bytes)
            }
            2 => is_mixed(map, short_length()?).then_some(Self::Mixed),
            4 => segments_order(map).map(Self::Segments),
            6 => {
                let length = short_length()?;
                let needed = 10 + 2 * usize::from(u16_at(map, 8)?);
                (needed..=size).contains(&length).then_some(Self::Trimmed)
            }
            8 => {
                let count = size_at(map, 8204)?;
                let is_long = (8208..=size).contains(&size_at(map, 4)?);
                (is_long && are_groups(map.get(8208..)?, count)).then_some(Self::MixedGroups)
            }
            10 => {
                let length = size_at(map, 4)?;
                let is_long = (20..=size).contains(&length);
                let count = size_at(map, 16)?;
                (is_long && (length - 20) / 2 >= count).then_some(Self::LongTrimmed)
            }
            format @ (12 | 13) => {
                let length = size_at(map, 4)?;
                let count = size_at(map, 12)?;
                let groups = map.get(16..length)?;
                are_groups(groups, count).then_some(if format == 12 {
                    Self::Groups
                } else {
                    Self::SameGlyph
                })
            }
            14 => are_variants(map).map(|()| Self::Variants),
            _ => None,
        }
    }

    fn find(self, map: &[u8], code: u32, glyph_count: u32) -> Option<u32> {
        let list = |start: usize, first: u32, count: u32| {
            let index = code.checked_sub(first).filter(|&index| index < count)?;
            u16_at(map, start + 2 * index as usize).map(u32::from)
        };
        match self {
            Self::Bytes => {
                let codes = map.get(6..262)?;
                codes.get(code as usize).map(|&glyph| u32::from(glyph))
            }
            Self::Mixed => find_mixed(map, code),
            Self::Segments(order) => {
                let code = u16::try_from(code).ok()?;
                let segments = Segments::new(map)?;
                let segment = match order {
                    Order::Good => segments.search(code).filter(|segment| segment.is_used()),
                    Order::Overlapping => segments.search_overlapping(code),
                    Order::Unsorted => segments.search_unsorted(code),
                }?;
                segments.glyph(segment, code, glyph_count)
            }
            Self::Trimmed => list(10, u16_at(map, 6)?.into(), u16_at(map, 8)?.into()),
            Self::LongTrimmed => list(20, u32_at(map, 12)?, u32_at(map, 16)?),
            Self::MixedGroups => {
                let (group, index) = find_group(map.get(8208..)?, size_at(map, 8204)?, code)?;
                group.checked_add(index)
            }
            Self::Groups => {
                let (group, index) = find_group(map.get(16..)?, size_at(map, 12)?, code)?;
                group.checked_add(index)
            }
            Self::SameGlyph => {
                let (group, _) = find_group(map.get(16..)?, size_at(map, 12)?, code)?;
                Some(group)
            }
            Self::Variants => None,
        }
    }
}

/// `tt_cmap2_validate`
fn is_mixed(map: &[u8], length: usize) -> bool {
    if length > map.len() || length < 518 {
        return false;
    }
    let keys = (0..256).filter_map(|key| u16_at(map, 6 + 2 * key));
    let count = usize::from(keys.max().unwrap_or(0) / 8) + 1;
    let glyphs = 518 + count * 8;
    glyphs <= map.len()
        && (0..count).all(|header| {
            let at = 518 + header * 8;
            let field = |field: usize| usize::from(u16_at(map, at + field).unwrap_or(0));
            let (count, offset) = (field(2), field(6));
            let first = at + 6 + offset;
            count == 0 || offset == 0 || (first >= glyphs && first + count * 2 <= length)
        })
}

/// `tt_cmap2_char_index`
fn find_mixed(map: &[u8], code: u32) -> Option<u32> {
    let [high, low] = u16::try_from(code).ok()?.to_be_bytes();
    let key = |byte: u8| u16_at(map, 6 + 2 * usize::from(byte));
    let header = if high == 0 {
        (key(low)? == 0).then_some(0)
    } else {
        Some(usize::from(key(high)? & !7)).filter(|&header| header != 0)
    }?;
    let at = 518 + header;
    let offset = usize::from(u16_at(map, at + 6)?);
    let index = u16::from(low).checked_sub(u16_at(map, at)?)?;
    if index >= u16_at(map, at + 2)? || offset == 0 {
        return None;
    }
    let glyph = u16_at(map, at + 6 + offset + 2 * usize::from(index))?;
    let delta = u16_at(map, at + 4)?;
    (glyph != 0).then(|| glyph.wrapping_add(delta).into())
}

/// The arrays of format 4
struct Segments<'a> {
    map: &'a [u8],
    count: usize,
}

struct Segment {
    start: u16,
    end: u16,
    delta: u16,
    /// Where `idRangeOffset` is, which counts from there
    at: usize,
    offset: u16,
}

impl Segment {
    fn is_used(&self) -> bool {
        self.offset != 0xffff
    }
}

impl<'a> Segments<'a> {
    fn new(map: &'a [u8]) -> Option<Self> {
        let count = usize::from(u16_at(map, 6)? / 2);
        Some(Self { map, count })
    }

    fn end(&self, index: usize) -> Option<u16> {
        u16_at(self.map, 14 + 2 * index)
    }

    fn get(&self, index: usize) -> Option<Segment> {
        if index >= self.count {
            return None;
        }
        let field = |field: usize| 14 + 2 * index + field * 2 * self.count;
        let at = 2 + field(3);
        let mut segment = Segment {
            start: u16_at(self.map, 2 + field(1))?,
            end: self.end(index)?,
            delta: u16_at(self.map, 2 + field(2))?,
            at,
            offset: u16_at(self.map, at)?,
        };
        // Some fonts have a wrong offset in the last segment.
        let is_last = index + 1 == self.count && (segment.start, segment.end) == (0xffff, 0xffff);
        if is_last && segment.offset != 0 {
            let beyond = at + usize::from(segment.offset) + 2 > self.map.len();
            if beyond {
                segment.delta = 1;
                segment.offset = 0;
            }
        }
        Some(segment)
    }

    /// `tt_cmap4_char_map_binary`
    fn search(&self, code: u16) -> Option<Segment> {
        self.get(self.position(code)?)
    }

    fn position(&self, code: u16) -> Option<usize> {
        let (mut min, mut max) = (0, self.count);
        while min < max {
            let middle = (min + max) / 2;
            if code < u16_at(self.map, 16 + 2 * (middle + self.count))? {
                max = middle;
            } else if code > self.end(middle)? {
                min = middle + 1;
            } else {
                return Some(middle);
            }
        }
        None
    }

    /// The same with segments that overlap: the first one that has the character and is not
    /// marked as unused. FreeType looks at all segments before that end behind the character, and
    /// if there is none, at those after it.
    fn search_overlapping(&self, code: u16) -> Option<Segment> {
        let found = self.position(code)?;
        let first = self.get(found)?;
        let mut best = first.is_used().then_some(first);
        for index in (0..found).rev() {
            if code > self.end(index)? {
                break;
            }
            let segment = self.without_correction(index)?;
            if segment.is_used() {
                best = Some(segment);
            }
        }
        if best.is_some() {
            return best;
        }
        for index in found + 1..self.count {
            let segment = self.without_correction(index)?;
            if code < segment.start {
                break;
            }
            if segment.is_used() {
                best = Some(segment);
            }
        }
        best
    }

    /// The wrong offset of the last segment is only looked for where the search ended.
    fn without_correction(&self, index: usize) -> Option<Segment> {
        let segment = self.get(index)?;
        let at = segment.at;
        Some(Segment {
            delta: u16_at(self.map, at - 2 * self.count)?,
            offset: u16_at(self.map, at)?,
            ..segment
        })
    }

    /// `tt_cmap4_char_map_linear`
    fn search_unsorted(&self, code: u16) -> Option<Segment> {
        for index in 0..self.count {
            let segment = self.get(index)?;
            if code < segment.start {
                break;
            }
            if code <= segment.end && segment.is_used() {
                return Some(segment);
            }
        }
        None
    }

    fn glyph(&self, segment: Segment, code: u16, glyph_count: u32) -> Option<u32> {
        let Segment {
            start,
            delta,
            at,
            offset,
            ..
        } = segment;
        if offset == 0 {
            return Some(code.wrapping_add(delta).into());
        }
        let place = at + usize::from(offset) + 2 * usize::from(code.checked_sub(start)?);
        let glyph = u16_at(self.map, place).filter(|&glyph| glyph != 0)?;
        Some(glyph.wrapping_add(delta).into()).filter(|&glyph| glyph < glyph_count)
    }
}

/// `tt_cmap4_validate`
fn segments_order(map: &[u8]) -> Option<Order> {
    let segments = Segments::new(map)?;
    let count = segments.count;
    let glyphs = 16 + 8 * count;
    if map.len() < glyphs {
        return None;
    }
    let mut order = Order::Good;
    let mut last = (0, 0);
    for index in 0..count {
        let segment = segments.without_correction(index)?;
        let Segment { start, end, .. } = segment;
        if start > end {
            return None;
        }
        if index > 0 && start <= last.1 {
            if last.0 > start || last.1 > end {
                order = Order::Unsorted;
            } else if order == Order::Good {
                order = Order::Overlapping;
            }
        }
        let is_end = index + 1 == count && (start, end) == (0xffff, 0xffff);
        if segment.offset != 0 && !is_end {
            let first = segment.at + usize::from(segment.offset);
            let needed = 2 * (usize::from(end - start) + 1);
            if !segment.is_used() || first < glyphs || first + needed > map.len() {
                return None;
            }
        }
        last = (start, end);
    }
    Some(order)
}

/// Checks the groups of `tt_cmap8_validate`, `tt_cmap12_validate` and `tt_cmap13_validate`.
fn are_groups(groups: &[u8], count: usize) -> bool {
    if count > groups.len() / 12 {
        return false;
    }
    let mut last = None;
    groups.chunks_exact(12).take(count).all(|group| {
        let (Some(start), Some(end)) = (u32_at(group, 0), u32_at(group, 4)) else {
            return false;
        };
        let is_good = start <= end && last.is_none_or(|last| start > last);
        last = Some(end);
        is_good
    })
}

/// `tt_cmap12_char_map_binary`: the glyph of a group, and how far the character is from its
/// start
fn find_group(groups: &[u8], count: usize, code: u32) -> Option<(u32, u32)> {
    let (mut min, mut max) = (0, count);
    while min < max {
        let middle = (min + max) / 2;
        let at = middle * 12;
        let start = u32_at(groups, at)?;
        if code < start {
            max = middle;
        } else if code > u32_at(groups, at + 4)? {
            min = middle + 1;
        } else {
            return Some((u32_at(groups, at + 8)?, code - start));
        }
    }
    None
}

/// `tt_cmap14_validate`
fn are_variants(map: &[u8]) -> Option<()> {
    let length = size_at(map, 2)?;
    let count = size_at(map, 6)?;
    let records = map.get(10..length)?;
    if count > records.len() / 11 {
        return None;
    }
    // Both lists have to be sorted and may only have characters of Unicode.
    let are_sorted = |start: usize, size: usize| {
        let list = map.get(start + 4..)?;
        let count = size_at(map, start)?;
        let mut next = 0;
        let mut entries = list.chunks_exact(size).take(count);
        let is_good = entries.all(|entry| {
            let first = u24_at(entry, 0).unwrap_or(0);
            let more = if size == 4 { u32::from(entry[3]) } else { 0 };
            let is_good = first >= next && first + more < 0x11_0000;
            next = first + more + 1;
            is_good
        });
        (is_good && count <= list.len() / size).then_some(())
    };
    let mut next = 1;
    for record in records.chunks_exact(11).take(count) {
        let selector = u24_at(record, 0)?;
        let [usual, others] = [size_at(record, 3)?, size_at(record, 7)?];
        if selector < next || usual >= length || others >= length {
            return None;
        }
        next = selector + 1;
        if usual != 0 {
            are_sorted(usual, 4)?;
        }
        if others != 0 {
            are_sorted(others, 5)?;
        }
    }
    Some(())
}

enum Variant {
    /// The glyph that the character always has
    Usual,
    Glyph(u32),
}

/// `tt_cmap14_char_var_index`
fn variant(map: &[u8], code: u32, selector: u32) -> Option<Variant> {
    let search =
        |start: usize, size: usize, order: &dyn Fn(usize) -> Option<std::cmp::Ordering>| {
            let (mut min, mut max) = (0, size_at(map, start)?);
            while min < max {
                let middle = (min + max) / 2;
                let at = start + 4 + middle * size;
                match order(at)? {
                    std::cmp::Ordering::Less => max = middle,
                    std::cmp::Ordering::Greater => min = middle + 1,
                    std::cmp::Ordering::Equal => return Some(at),
                }
            }
            None
        };
    let record = search(6, 11, &|at| Some(selector.cmp(&u24_at(map, at)?)))?;
    let [usual, others] = [size_at(map, record + 3)?, size_at(map, record + 7)?];
    if usual != 0 {
        let in_range = |at: usize| {
            let first = u24_at(map, at)?;
            let last = first + u32::from(u8_at(map, at + 3)?);
            Some(code.clamp(first, last)).map(|nearest| code.cmp(&nearest))
        };
        if search(usual, 4, &in_range).is_some() {
            return Some(Variant::Usual);
        }
    }
    if others == 0 {
        return None;
    }
    let mapping = search(others, 5, &|at| Some(code.cmp(&u24_at(map, at)?)))?;
    u16_at(map, mapping + 3).map(|glyph| Variant::Glyph(glyph.into()))
}
