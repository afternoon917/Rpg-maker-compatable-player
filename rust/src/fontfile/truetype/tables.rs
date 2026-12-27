//! The tables of the file: where the glyphs are (`ttpload.c`), how wide they are (`ttmtx.c`) and
//! what the programs need (`maxp`)

use super::math;

/// A table as the directory of the file describes it
#[derive(Clone, Copy, Default)]
pub struct Table<'a> {
    /// From the start of the table to the end of the file, because FreeType reads some tables
    /// beyond their end. Empty for a table that is missing or has the length 0.
    pub bytes: &'a [u8],
    pub length: usize,
}

impl<'a> Table<'a> {
    pub fn is_missing(&self) -> bool {
        self.length == 0 || self.bytes.is_empty()
    }

    /// The table without the rest of the file
    pub fn inside(&self) -> &'a [u8] {
        self.bytes.get(..self.length).unwrap_or(self.bytes)
    }
}

/// The tables for TrueType outlines. They stay with the owner of the file, who gives the same
/// ones to every call.
#[derive(Clone, Copy, Default)]
pub struct Tables<'a> {
    pub head: Table<'a>,
    pub maxp: Table<'a>,
    pub hhea: Table<'a>,
    pub hmtx: Table<'a>,
    pub vhea: Table<'a>,
    pub vmtx: Table<'a>,
    pub os2: Table<'a>,
    pub post: Table<'a>,
    pub glyf: Table<'a>,
    pub loca: Table<'a>,
    /// Bytes from the start of `loca` to the nearest table behind it, or else to the end of the
    /// file. Some fonts give a wrong length for `loca`, which is then made longer.
    pub loca_space: usize,
    /// `cvt `: distances for the programs
    pub cvt: Table<'a>,
    /// The program of the font: functions
    pub fpgm: Table<'a>,
    /// The program for each new size
    pub prep: Table<'a>,
    pub hdmx: Table<'a>,
    /// `axisCount` if the font is variable, so if FreeType accepts `fvar`
    /// (`FT_HAS_MULTIPLE_MASTERS`). The program always uses the default instance, but HarfBuzz
    /// asks for the axes and from then on the programs of the font can see them.
    pub variation_axes: Option<u16>,
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_be_bytes(*bytes))
}

pub fn i16_at(bytes: &[u8], at: usize) -> Option<i16> {
    u16_at(bytes, at).map(|value| value as i16)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes))
}

/// `TT_MaxProfile`: sizes for the programs of the font
#[derive(Clone, Copy, Debug, Default)]
pub struct Limits {
    pub glyphs: u32,
    pub twilight_points: usize,
    pub storage: usize,
    pub functions: usize,
    pub instructions: usize,
    pub stack: usize,
}

impl Limits {
    /// `tt_face_load_maxp`
    pub fn read(maxp: &Table) -> Self {
        let field = |at: usize| maxp.bytes.get(..32).and_then(|bytes| u16_at(bytes, at));
        let field = |at| usize::from(field(at).unwrap_or(0));
        let glyphs = u16_at(maxp.bytes, 4).unwrap_or(0);
        let limits = Self {
            glyphs: u32::from(glyphs),
            ..Self::default()
        };
        let version = u32_at(maxp.bytes, 0).unwrap_or(0) as i32;
        if version < 0x10000 || maxp.bytes.len() < 32 {
            return limits;
        }
        Self {
            twilight_points: field(16).min(0xffff - 4),
            storage: field(18),
            functions: field(20).max(64),
            instructions: field(22),
            stack: field(24),
            ..limits
        }
    }
}

/// `loca`: where each glyph begins in `glyf`
pub struct Locations {
    /// `num_locations`
    pub count: usize,
    is_long: bool,
    /// `num_glyphs`: fewer than in `maxp` if `loca` is too short
    pub glyphs: u32,
}

impl Locations {
    /// `tt_face_load_loca`
    pub fn read(tables: &Tables, glyphs: u32) -> Option<Self> {
        if tables.loca.is_missing() {
            return None;
        }
        let is_long = i16_at(tables.head.bytes, 50)? != 0;
        let size = if is_long { 4 } else { 2 };
        let mut locations = Self {
            count: tables.loca.length.min(0x10000 * size) / size,
            is_long,
            glyphs,
        };
        let needed = glyphs as usize + 1;
        if locations.count < needed {
            if needed * size <= tables.loca_space {
                locations.count = needed;
            } else {
                locations.glyphs = locations.count.saturating_sub(1) as u32;
            }
        }
        (locations.count * size <= tables.loca.bytes.len()).then_some(locations)
    }

    fn location(&self, loca: &[u8], glyph: usize) -> Option<usize> {
        if glyph >= self.count {
            None
        } else if self.is_long {
            u32_at(loca, glyph * 4).map(|at| at as usize)
        } else {
            u16_at(loca, glyph * 2).map(|at| usize::from(at) * 2)
        }
    }

    /// `tt_face_get_location`: the first byte in `glyf`, and how many bytes
    pub fn get(&self, tables: &Tables, glyph: u32) -> (usize, usize) {
        let glyph = glyph as usize;
        let end = tables.glyf.length;
        let first = self.location(tables.loca.bytes, glyph).unwrap_or(0);
        let mut next = self.location(tables.loca.bytes, glyph + 1).unwrap_or(first);
        if first > end {
            return (0, 0);
        }
        if next > end {
            if glyph + 2 != self.count {
                return (0, 0);
            }
            next = end;
        }
        // The positions should go up. If they do not, the end is not known.
        let length = next.checked_sub(first).unwrap_or(end - first);
        (first, length)
    }
}

/// `TT_HoriHeader` and `TT_OS2`, as far as they are needed for each glyph
pub struct Bearings {
    /// `number_Of_HMetrics`
    wide: usize,
    /// `number_Of_VMetrics` if there are vertical metrics
    high: Option<usize>,
    /// Else these are used.
    ascender: i16,
    descender: i16,
}

/// Font units
pub struct GlyphMetrics {
    pub left: i16,
    pub advance: u16,
    pub top: i16,
    pub vertical_advance: u16,
}

impl Bearings {
    pub fn read(tables: &Tables) -> Option<Self> {
        let hhea = tables.hhea.bytes.get(..36)?;
        let mut high = None;
        if !tables.vhea.is_missing() {
            let count = u16_at(tables.vhea.bytes, 34)?;
            high = (!tables.vmtx.is_missing()).then_some(usize::from(count));
        }
        let vertical = Os2::read(&tables.os2)
            .map(|os2| (os2.typo_ascender, os2.typo_descender))
            .or_else(|| Some((i16_at(hhea, 4)?, i16_at(hhea, 6)?)))?;
        Some(Self {
            wide: usize::from(u16_at(hhea, 34)?),
            high,
            ascender: vertical.0,
            descender: vertical.1,
        })
    }

    /// `tt_get_metrics`. The top of the glyph counts if there are no vertical metrics.
    pub fn of_glyph(&self, tables: &Tables, glyph: u32, top: i16) -> GlyphMetrics {
        let (left, advance) = bearing_and_advance(&tables.hmtx, self.wide, glyph as usize);
        let (top, vertical_advance) = match self.high {
            Some(count) => bearing_and_advance(&tables.vmtx, count, glyph as usize),
            None => (
                self.ascender.wrapping_sub(top),
                (i32::from(self.ascender) - i32::from(self.descender)).unsigned_abs() as u16,
            ),
        };
        GlyphMetrics {
            left,
            advance,
            top,
            vertical_advance,
        }
    }
}

/// `tt_face_get_metrics`: bearing and advance. `count` glyphs have both, those after them only a
/// bearing and the advance of the last one before.
pub fn bearing_and_advance(table: &Table, count: usize, glyph: usize) -> (i16, u16) {
    let bytes = table.inside();
    let both = |at: usize| Some((i16_at(bytes, at + 2)?, u16_at(bytes, at)?));
    let bearing_only = |last: usize| {
        let bearing = i16_at(bytes, last * 4 + 4 + (glyph - count) * 2);
        Some((bearing.unwrap_or(0), u16_at(bytes, last * 4)?))
    };
    match count.checked_sub(1) {
        Some(last) if glyph > last => bearing_only(last),
        Some(_) => both(glyph * 4),
        None => None,
    }
    .unwrap_or((0, 0))
}

/// `TT_OS2`
pub struct Os2 {
    /// `fsSelection`
    pub selection: u16,
    typo_ascender: i16,
    typo_descender: i16,
    typo_line_gap: i16,
    pub win_ascent: u16,
    pub win_descent: u16,
}

impl Os2 {
    /// `tt_face_load_os2`: old tables are shorter than what is read.
    pub fn read(table: &Table) -> Option<Self> {
        if table.is_missing() {
            return None;
        }
        let bytes = table.bytes;
        let version = u16_at(bytes, 0)?;
        let size = match version {
            0 => 78,
            1 => 86,
            2..5 => 96,
            _ => 100,
        };
        if version == 0xffff || bytes.len() < size {
            return None;
        }
        Some(Self {
            selection: u16_at(bytes, 62)?,
            typo_ascender: i16_at(bytes, 68)?,
            typo_descender: i16_at(bytes, 70)?,
            typo_line_gap: i16_at(bytes, 72)?,
            win_ascent: u16_at(bytes, 74)?,
            win_descent: u16_at(bytes, 76)?,
        })
    }
}

/// What `FT_Face` tells about the size of all glyphs, in font units
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceMetrics {
    pub units_per_em: u16,
    /// `Flags & 8`: the font wants only sizes with whole pixels for each em.
    pub is_whole_size: bool,
    pub ascender: i16,
    pub descender: i16,
    pub height: i16,
    pub max_advance: i16,
}

impl FaceMetrics {
    /// `sfnt_load_face`. `None` if FreeType refuses the font for its units.
    pub fn read(head: &Table, hhea: &Table, os2: &Table) -> Option<Self> {
        let units_per_em = u16_at(head.bytes, 18)?;
        if !(16..=16384).contains(&units_per_em) {
            return None;
        }
        let hhea = hhea.bytes.get(..36)?;
        let from_hhea = [i16_at(hhea, 4)?, i16_at(hhea, 6)?, i16_at(hhea, 8)?];
        let max_advance = i16_at(hhea, 10)?;
        let is_empty = from_hhea[..2] == [0, 0];
        let [ascender, descender, line_gap] = match Os2::read(os2) {
            Some(os2) if os2.selection & 128 != 0 || is_empty => {
                let typo = [os2.typo_ascender, os2.typo_descender, os2.typo_line_gap];
                if os2.selection & 128 != 0 || typo[..2] != [0, 0] {
                    typo
                } else {
                    let descent = (os2.win_descent as i16).wrapping_neg();
                    [os2.win_ascent as i16, descent, 0]
                }
            }
            _ => from_hhea,
        };
        Some(Self {
            units_per_em,
            is_whole_size: u16_at(head.bytes, 16)? & 8 != 0,
            ascender,
            descender,
            height: ascender
                .wrapping_sub(descender)
                .wrapping_add(line_gap)
                .wrapping_abs(),
            max_advance,
        })
    }
}

/// `hdmx`: widths in pixels for some sizes, made by the author of the font
pub struct DeviceWidths {
    /// Pixels per em, and where the widths begin, sorted
    records: Vec<(u8, usize)>,
}

impl DeviceWidths {
    /// `tt_face_load_hdmx`. A table with mistakes counts as missing.
    pub fn read(hdmx: &Table, glyphs: u32) -> Self {
        let bytes = hdmx.inside();
        Self {
            records: Self::records(bytes, glyphs as usize).unwrap_or_default(),
        }
    }

    fn records(bytes: &[u8], glyphs: usize) -> Option<Vec<(u8, usize)>> {
        let count = usize::from(u16_at(bytes, 2)?);
        let mut size = u32_at(bytes, 4)? as usize;
        // Two fonts are known that have 0xffff in the upper half.
        if size >= 0xffff_0000 {
            size &= 0xffff;
        }
        if !(1..=255).contains(&count) || size != (glyphs + 2).next_multiple_of(4) {
            return None;
        }
        let mut records: Vec<_> = (0..count)
            .map(|record| 8 + record * size)
            .take_while(|start| start + size <= bytes.len())
            .map(|start| (bytes.get(start).copied().unwrap_or(0), start + 2))
            .collect();
        records.sort_by_key(|(ppem, _)| *ppem);
        Some(records)
    }

    /// `tt_face_get_device_metrics`: where the widths for a size begin
    pub fn for_size(&self, ppem: u16) -> Option<usize> {
        let (mut min, mut max) = (0, self.records.len());
        while min < max {
            let middle = (min + max) / 2;
            let (record, start) = self.records.get(middle)?;
            match u16::from(*record).cmp(&ppem) {
                std::cmp::Ordering::Greater => max = middle,
                std::cmp::Ordering::Less => min = middle + 1,
                std::cmp::Ordering::Equal => return Some(*start),
            }
        }
        None
    }
}

/// `tt_face_load_cvt`: font units, not yet scaled
pub fn control_values(cvt: &Table) -> impl Iterator<Item = i64> {
    let values = cvt.inside().chunks_exact(2);
    values.map(|value| i64::from(i16::from_be_bytes([value[0], value[1]])))
}

/// `isFixedPitch` of `post`
pub fn is_fixed_pitch(post: &Table) -> bool {
    let post = post.bytes.get(..32);
    post.and_then(|post| u32_at(post, 12)).unwrap_or(0) != 0
}

/// `FT_Size_Metrics` for all glyphs: `ft_recompute_scaled_metrics`
pub fn size_metrics(
    face: &FaceMetrics,
    x_scale: i64,
    y_scale: i64,
) -> crate::fontfile::SizeMetrics {
    let scaled = |value: i16, scale: i64| math::mul_fix(i64::from(value), scale);
    crate::fontfile::SizeMetrics {
        ascender: math::ceil(scaled(face.ascender, y_scale)) as i32,
        descender: math::floor(scaled(face.descender, y_scale)) as i32,
        height: math::round(scaled(face.height, y_scale)) as i32,
        max_advance: math::round(scaled(face.max_advance, x_scale)) as i32,
    }
}
