//! Bitmaps in a font for some sizes (`ttsbit.c`): `EBLC` and `EBDT`, their older names `bloc` and
//! `bdat`, and with colors `CBLC` and `CBDT`, or `sbix` of Apple

use super::directory::Directory;
use super::read::{i8_at, i16_at, size_at, tag_at, u8_at, u16_at, u32_at};
use crate::fontfile::truetype::Table;
use crate::fontfile::truetype::math::{div_fix, mul_fix};
use crate::fontfile::{Pixels, SizeMetrics, StrikeSize};
use crate::gfx::png;

/// `sbit_table_type`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `EBLC`, `bloc`
    Gray,
    /// `CBLC`
    Color,
    /// `sbix`
    Apple,
}

const RECORD_SIZE: usize = 48;

/// The tables of the file, for one call
#[derive(Clone, Copy)]
pub struct BitmapTables<'a> {
    pub kind: Kind,
    /// Where the pictures are
    index: &'a [u8],
    /// `ebdt_start`, `ebdt_size`
    data: &'a [u8],
}

impl<'a> BitmapTables<'a> {
    /// `tt_face_load_sbit`: also gives how many sizes there are.
    pub fn find(file: &'a [u8], directory: &Directory) -> Option<(Self, usize)> {
        let find = |tag| Some(directory.find(file, tag)).filter(|table| !table.is_missing());
        let (kind, index) = None
            .or_else(|| Some((Kind::Color, find(b"CBLC")?)))
            .or_else(|| Some((Kind::Gray, find(b"EBLC").or_else(|| find(b"bloc"))?)))
            .or_else(|| Some((Kind::Apple, find(b"sbix")?)))?;
        let index = Some(index.inside()).filter(|index| index.len() >= 8)?;
        let count = size_at(index, 4).filter(|&count| count < 0x10000)?;
        if kind == Kind::Apple {
            let is_known = u16_at(index, 0)? >= 1 && matches!(u16_at(index, 2)?, 1 | 3);
            let count = count.min((index.len() - 8) / 4);
            let tables = Self {
                kind,
                index,
                data: index,
            };
            return is_known.then_some((tables, count));
        }
        let version = [u16_at(index, 0)?, u16_at(index, 2)?];
        if !matches!(version, [2 | 3, _] | [_, 0x200 | 0x300]) {
            return None;
        }
        let data = find(b"CBDT")
            .or_else(|| find(b"EBDT"))
            .or_else(|| find(b"bdat"));
        // Without the pictures the font counts as one with colors anyway.
        let count = if data.is_some() { count } else { 0 };
        let count = count.min((index.len() - 8) / RECORD_SIZE);
        let data = data.unwrap_or_default().inside();
        Some((Self { kind, index, data }, count))
    }

    /// `tt_face_load_strike_metrics` for all sizes that can be used
    pub fn strikes(&self, count: usize, units_per_em: u16, hhea: &Table) -> Vec<Strike> {
        let strikes = (0..count).filter_map(|index| match self.kind {
            Kind::Apple => self.apple_strike(index, units_per_em, hhea),
            _ => self.strike(index, units_per_em),
        });
        strikes
            .filter(|strike| strike.x_ppem != 0 && strike.y_ppem != 0)
            .collect()
    }

    fn strike(&self, index: usize, units_per_em: u16) -> Option<Strike> {
        let record = self.record(index)?;
        let signed = |at| i8_at(record, at).map(i32::from);
        let (x_ppem, y_ppem) = (u8_at(record, 44)?, u8_at(record, 45)?);
        let (mut ascender, mut descender) = (signed(16)?, signed(17)?);
        let (highest, lowest) = (signed(24)?, signed(25)?);
        // Many fonts have mistakes here.
        if descender > 0 && lowest < 0 {
            descender = -descender;
        } else if descender == 0 && ascender == 0 {
            (ascender, descender) = if highest != 0 || lowest != 0 {
                (highest, lowest)
            } else {
                (y_ppem.into(), 0)
            };
        }
        let mut height = ascender - descender;
        if height == 0 {
            height = y_ppem.into();
            descender = ascender - height;
        }
        let max_advance = signed(22)? + i32::from(u8_at(record, 18)?) + signed(23)?;
        let scale = |ppem: u8| div_fix(i64::from(ppem) * 64, units_per_em.into());
        Some(Strike {
            index,
            x_ppem: x_ppem.into(),
            y_ppem: y_ppem.into(),
            scales: (scale(x_ppem), scale(y_ppem)),
            height: height as i16,
            metrics: SizeMetrics {
                ascender: ascender * 64,
                descender: descender * 64,
                height: height * 64,
                max_advance: max_advance * 64,
            },
        })
    }

    fn record(&self, index: usize) -> Option<&'a [u8]> {
        self.index
            .get(8 + RECORD_SIZE * index..)?
            .get(..RECORD_SIZE)
    }

    fn apple_strike(&self, index: usize, units_per_em: u16, hhea: &Table) -> Option<Strike> {
        let ppem = u16_at(self.data, size_at(self.index, 8 + 4 * index)?)?;
        let scale = div_fix(i64::from(ppem) * 64, units_per_em.into());
        // Zeros without the table
        let field = |at| {
            hhea.bytes
                .get(..36)
                .and_then(|hhea| i16_at(hhea, at))
                .unwrap_or(0)
        };
        let [ascender, descender, gap, widest] = [4, 6, 8, 10].map(|at| i64::from(field(at)));
        // `advance_Width_Max` has no sign.
        let widest = i64::from(widest as u16);
        let scaled = |value| mul_fix(value, scale);
        let height = scaled(ascender - descender + gap);
        // The program only uses values that fit.
        let cut = |value: i64| value.clamp(-1 << 30, 1 << 30) as i32;
        Some(Strike {
            index,
            x_ppem: ppem,
            y_ppem: ppem,
            scales: (scale, scale),
            height: (height >> 6) as i16,
            metrics: SizeMetrics {
                ascender: cut(scaled(ascender)),
                descender: cut(scaled(descender)),
                height: cut(height),
                max_advance: cut(scaled(widest)),
            },
        })
    }

    /// `tt_face_load_sbit_image`
    pub fn load(&self, strike: &Strike, glyph: u32, glyph_count: u32) -> Result<Bitmap, Failure> {
        if self.kind == Kind::Apple {
            return self.load_apple(strike, glyph, glyph_count);
        }
        let mut decoder = Decoder::new(self, strike).ok_or(Failure::Broken)?;
        decoder.image(glyph, (0, 0), 0)?;
        let Metrics {
            left, top, advance, ..
        } = decoder.metrics.unwrap_or_default();
        Ok(Bitmap {
            left: left.into(),
            top: top.into(),
            bearings: (i32::from(left) * 64, i32::from(top) * 64),
            advance: i32::from(advance) * 64,
            ..decoder.bitmap
        })
    }

    /// `tt_face_load_sbix_image`. The advance is not set: it comes from `hmtx` of
    /// [`Bitmap::source`].
    fn load_apple(&self, strike: &Strike, glyph: u32, count: u32) -> Result<Bitmap, Failure> {
        let broken = Failure::Broken;
        let start = size_at(self.index, 8 + 4 * strike.index).ok_or(broken)?;
        let strike = self.data.get(start..).ok_or(broken)?;
        let mut glyph = glyph;
        let mut is_mirrored = false;
        // A picture can say that it is the same as another one.
        for _ in 0..=4 {
            let at = 4 + 4 * glyph as usize;
            if glyph > count {
                return Err(broken);
            }
            let start = size_at(strike, at).ok_or(broken)?;
            let end = size_at(strike, at + 4).ok_or(broken)?;
            if start == end {
                return Err(Failure::Missing);
            }
            let picture = strike.get(start..end).filter(|picture| picture.len() >= 8);
            let picture = picture.ok_or(broken)?;
            match &tag_at(picture, 4).ok_or(broken)? {
                b"png " => {
                    let place = [0, 2].map(|at| i16_at(picture, at).unwrap_or(0));
                    return apple_picture(&picture[8..], place, is_mirrored, glyph).ok_or(broken);
                }
                b"flip" => is_mirrored = !is_mirrored,
                b"dupe" => (),
                _ => return Err(broken),
            }
            glyph = u16_at(picture, 8).unwrap_or(0).into();
        }
        Err(broken)
    }
}

fn apple_picture(png: &[u8], [x, y]: [i16; 2], is_mirrored: bool, glyph: u32) -> Option<Bitmap> {
    let (width, height) = png::glyph_size(png)?;
    if width.max(height) > 0x7fff {
        return None;
    }
    let mut pixels = png::read_glyph(png)?;
    if is_mirrored {
        for line in pixels.chunks_exact_mut(width as usize * 4) {
            line.as_chunks_mut::<4>().0.reverse();
        }
    }
    let (left, top) = (x.into(), y.wrapping_add(height as i16).into());
    Some(Bitmap {
        width: width as usize,
        height: height as usize,
        depth: 32,
        bytes: pixels,
        left,
        top,
        bearings: (left * 64, top * 64),
        advance: 0,
        source: Some(glyph),
    })
}

/// One of `available_sizes`
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    /// Its number in the table (`sbit_strike_map`)
    index: usize,
    pub x_ppem: u16,
    pub y_ppem: u16,
    /// `x_scale`, `y_scale`
    pub scales: (i64, i64),
    height: i16,
    pub metrics: SizeMetrics,
}

impl Strike {
    pub fn size(&self) -> StrikeSize {
        StrikeSize {
            // `FT_Open_Face` changes the sign, and sets it to 0 if there is no such number.
            height: self.height.checked_abs().unwrap_or(0).into(),
            y_ppem: i32::from(self.y_ppem) * 64,
        }
    }
}

/// `ft_gray_for_premultiplied_srgb_bgra`
fn gray(&[blue, green, red, alpha]: &[u8; 4]) -> u8 {
    let part = |factor: u32, color: u8| factor * u32::from(color) * u32::from(color);
    let light = part(4731, blue) + part(46868, green) + part(13937, red);
    let alpha = u32::from(alpha);
    let covered = (light >> 16).checked_div(alpha).unwrap_or(0);
    alpha.wrapping_sub(covered) as u8
}

/// Why there is no picture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `Missing_Bitmap`: the font has none for this glyph and size.
    Missing,
    Broken,
}

/// `FT_Bitmap` and `TT_SBit_Metrics`
#[derive(Clone, Debug, Default)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// `bit_depth`: 1, 2, 4, 8 or 32
    depth: usize,
    /// Each row begins with a new byte.
    bytes: Vec<u8>,
    pub left: i32,
    pub top: i32,
    /// `horiBearingX`, `horiBearingY`, 64 for each pixel
    pub bearings: (i32, i32),
    /// 64 for each pixel. For `sbix` it is not known here.
    pub advance: i32,
    /// In `sbix`: the glyph that has the picture
    pub source: Option<u32>,
}

impl Bitmap {
    pub fn is_color(&self) -> bool {
        self.depth == 32
    }

    fn pitch(&self) -> usize {
        (self.width * self.depth).div_ceil(8)
    }

    /// Draws as `FTFont` does it: all that is not in color counts as a picture with one bit for
    /// each pixel, also where the font has shades of gray. `with_colors` is `FT_LOAD_COLOR`.
    pub fn pixels(mut self, with_colors: bool) -> Pixels {
        if self.is_color() {
            if with_colors {
                return Pixels::Color(self.bytes);
            }
            self.depth = 8;
            self.bytes = self.bytes.as_chunks().0.iter().map(gray).collect();
        }
        let pitch = self.pitch();
        let rows = self.bytes.chunks_exact(pitch.max(1));
        let bit = |row: &[u8], x: usize| row[x / 8] << (x % 8) & 0x80 != 0;
        let row = |row| (0..self.width).map(move |x| if bit(row, x) { 255 } else { 0 });
        Pixels::Mask(rows.flat_map(row).collect())
    }
}

/// `TT_SBit_MetricsRec`: whole pixels
#[derive(Clone, Copy, Default)]
struct Metrics {
    width: u8,
    height: u8,
    left: i8,
    top: i8,
    advance: u8,
}

/// `TT_SBitDecoderRec`
struct Decoder<'a> {
    /// All of the first table
    index: &'a [u8],
    /// The ranges of glyphs of this size, 8 bytes for each
    ranges: &'a [u8],
    /// Where they begin
    start: usize,
    data: &'a [u8],
    depth: usize,
    metrics: Option<Metrics>,
    is_allocated: bool,
    bitmap: Bitmap,
}

type Position = (i32, i32);

impl<'a> Decoder<'a> {
    /// `tt_sbit_decoder_init`
    fn new(tables: &BitmapTables<'a>, strike: &Strike) -> Option<Self> {
        let record = tables.record(strike.index)?;
        let start = size_at(record, 0)?;
        let count = size_at(record, 8)?;
        let ranges = tables.index.get(start..)?;
        Some(Self {
            index: tables.index,
            ranges: ranges.get(..count.checked_mul(8)?)?,
            start,
            data: tables.data,
            depth: u8_at(record, 46)?.into(),
            metrics: None,
            is_allocated: false,
            bitmap: Bitmap::default(),
        })
    }

    /// `tt_sbit_decoder_load_metrics`: gives the rest of the bytes.
    fn read_metrics<'b>(&mut self, bytes: &'b [u8], is_big: bool) -> Result<&'b [u8], Failure> {
        let read = || {
            Some(Metrics {
                height: u8_at(bytes, 0)?,
                width: u8_at(bytes, 1)?,
                left: i8_at(bytes, 2)?,
                top: i8_at(bytes, 3)?,
                advance: u8_at(bytes, 4)?,
            })
        };
        self.metrics = Some(read().ok_or(Failure::Broken)?);
        // The big ones also have some for text from top to bottom.
        let size = if is_big { 8 } else { 5 };
        bytes.get(size..).ok_or(Failure::Broken)
    }

    /// `tt_sbit_decoder_load_image`
    fn image(&mut self, glyph: u32, place: Position, depth: u32) -> Result<(), Failure> {
        if depth > 100 {
            return Err(Failure::Broken);
        }
        let found = self.find(glyph)?;
        let (format, start, size) = found.ok_or(if depth == 0 {
            Failure::Missing
        } else {
            Failure::Broken
        })?;
        let picture = self.data.get(start..).and_then(|data| data.get(..size));
        let picture = picture.filter(|picture| !picture.is_empty());
        self.bitmap(format, picture.ok_or(Failure::Broken)?, place, depth)
    }

    /// Where the picture of a glyph is: its format, start and size
    fn find(&mut self, glyph: u32) -> Result<Option<(u16, usize, usize)>, Failure> {
        let field = |range: &[u8], at| u16_at(range, at).map_or(0, u32::from);
        let mut ranges = self.ranges.chunks_exact(8);
        let range = ranges.find(|range| (field(range, 0)..=field(range, 2)).contains(&glyph));
        let Some(range) = range else {
            return Ok(None);
        };
        let table = self.index.get(self.start..).unwrap_or_default();
        let table = table.get(size_at(range, 4).unwrap_or(0)..);
        let table = table.ok_or(Failure::Broken)?;
        Ok(self.find_in(table, (glyph - field(range, 0)) as usize, glyph))
    }

    /// `number`: of the glyph in the range
    fn find_in(&mut self, table: &[u8], number: usize, glyph: u32) -> Option<(u16, usize, usize)> {
        let format = u16_at(table, 2)?;
        let first = u32_at(table, 4)?;
        let list = &table[8..];
        let short = |at| u16_at(list, at).map(u32::from);
        let (start, end) = match u16_at(table, 0)? {
            1 => (u32_at(list, 4 * number)?, u32_at(list, 4 * number + 4)?),
            2 => {
                let size = size_at(list, 0)?;
                self.read_metrics(&list[4..], true).ok()?;
                return place(format, first, size, number);
            }
            3 => (short(2 * number)?, short(2 * number + 2)?),
            4 => {
                let entries = list.get(4..)?;
                let count = size_at(list, 0)?;
                // One more entry tells where the last picture ends.
                if count.checked_add(1)? > entries.len() / 4 {
                    return None;
                }
                let mut entries = entries.chunks_exact(4).take(count);
                let entry =
                    entries.position(|entry| u16_at(entry, 0).map(u32::from) == Some(glyph))?;
                let at = 4 + 4 * entry;
                (short(at + 2)?, short(at + 6)?)
            }
            5 | 19 => {
                list.get(..16)?;
                let size = size_at(list, 0)?;
                let list = self.read_metrics(&list[4..], true).ok()?;
                let glyphs = list.get(4..)?;
                let count = size_at(list, 0)?;
                if count > glyphs.len() / 2 {
                    return None;
                }
                let mut glyphs = glyphs.chunks_exact(2).take(count);
                let number =
                    glyphs.position(|entry| u16_at(entry, 0).map(u32::from) == Some(glyph))?;
                return place(format, first, size, number);
            }
            _ => return None,
        };
        // An empty picture means that there is none, but in format 4 it is a mistake.
        if start > end || (start == end && u16_at(table, 0)? != 4) {
            return None;
        }
        Some((
            format,
            (first as usize).saturating_add(start as usize),
            (end - start) as usize,
        ))
    }

    /// `tt_sbit_decoder_load_bitmap`
    fn bitmap(
        &mut self,
        format: u16,
        bytes: &[u8],
        place: Position,
        depth: u32,
    ) -> Result<(), Failure> {
        let bytes = match format {
            1 | 2 | 8 | 17 => self.read_metrics(bytes, false)?,
            6 | 7 | 9 | 18 => self.read_metrics(bytes, true)?,
            5 | 19 => bytes,
            _ => return Err(Failure::Broken),
        };
        if format == 8 && bytes.is_empty() {
            // Sic: this is no error, the glyph is empty.
            return Ok(());
        }
        // Can be missing where another table should have them
        let metrics = self.metrics.ok_or(Failure::Broken)?;
        let (width, height) = (usize::from(metrics.width), usize::from(metrics.height));
        if !self.is_allocated {
            if !matches!(self.depth, 1 | 2 | 4 | 8 | 32) {
                return Err(Failure::Broken);
            }
            self.bitmap.width = width;
            self.bitmap.height = height;
            self.bitmap.depth = self.depth;
            self.bitmap.bytes = vec![0; self.bitmap.pitch() * height];
            self.is_allocated = !self.bitmap.bytes.is_empty();
        }
        match format {
            1 | 6 => self.byte_aligned(bytes, metrics, place),
            2 | 7 => {
                let bits = (width * height).div_ceil(8);
                let aligned = height * width.div_ceil(8);
                if bits < aligned && aligned == bytes.len() {
                    self.byte_aligned(bytes, metrics, place)
                } else {
                    self.bit_aligned(bytes, metrics, place)
                }
            }
            5 => self.bit_aligned(bytes, metrics, place),
            8 => self.compound(&bytes[1..], place, depth),
            9 => self.compound(bytes, place, depth),
            _ => self.png(bytes, metrics, place),
        }
    }

    /// Where a part begins in the picture, if it is inside of it
    fn start_of(&self, metrics: Metrics, (x, y): Position) -> Result<(usize, usize), Failure> {
        let start = |at: i32, size: u8, limit: usize| {
            let at = usize::try_from(at).ok();
            at.filter(|at| at + usize::from(size) <= limit)
        };
        let x = start(x, metrics.width, self.bitmap.width);
        let y = start(y, metrics.height, self.bitmap.height);
        x.zip(y).ok_or(Failure::Broken)
    }

    /// `tt_sbit_decoder_load_byte_aligned`: each row begins with a new byte. Sic: `x` counts
    /// bits, also if a pixel has several.
    fn byte_aligned(
        &mut self,
        bytes: &[u8],
        metrics: Metrics,
        place: Position,
    ) -> Result<(), Failure> {
        if !self.is_allocated {
            return Ok(());
        }
        let (x, y) = self.start_of(metrics, place)?;
        let line_bits = usize::from(metrics.width) * self.depth;
        let size = line_bits.div_ceil(8);
        let height = usize::from(metrics.height);
        let bytes = bytes.get(..size * height).ok_or(Failure::Broken)?;
        if size == 0 {
            return Ok(());
        }
        let pitch = self.bitmap.pitch();
        for (row, line) in bytes.chunks_exact(size).enumerate() {
            let start = (y + row) * pitch + x / 8;
            let last = line_bits % 8;
            for (column, &byte) in line.iter().enumerate() {
                let is_cut = last != 0 && column + 1 == size;
                let byte = if is_cut {
                    byte & (0xff00 >> last) as u8
                } else {
                    byte
                };
                self.add(start + column, byte, x % 8);
            }
        }
        Ok(())
    }

    /// Adds eight pixels, moved to the right.
    fn add(&mut self, at: usize, byte: u8, shift: usize) {
        let [first, second] = (u16::from(byte) << 8 >> shift).to_be_bytes();
        for (at, part) in [(at, first), (at + 1, second)] {
            if part != 0
                && let Some(to) = self.bitmap.bytes.get_mut(at)
            {
                *to |= part;
            }
        }
    }

    /// `tt_sbit_decoder_load_bit_aligned`: the rows follow each other without a gap. Sic: some
    /// pixels of a narrow part of another glyph get lost, because a byte is thrown away too early.
    fn bit_aligned(
        &mut self,
        bytes: &[u8],
        metrics: Metrics,
        place: Position,
    ) -> Result<(), Failure> {
        let (x, y) = self.start_of(metrics, place)?;
        let line_bits = usize::from(metrics.width) * self.depth;
        let height = usize::from(metrics.height);
        if (line_bits * height).div_ceil(8) > bytes.len() {
            return Err(Failure::Broken);
        }
        let mut bytes = bytes.iter().map(|&byte| u16::from(byte));
        let mut read = || bytes.next().unwrap_or(0);
        // The byte that was read last is the high one.
        let mut value = 0;
        let mut shift = 0;
        let x_bits = x % 8;
        for row in 0..height {
            let start = (y + row) * self.bitmap.pitch() + x / 8;
            let line = self.bitmap.bytes.get_mut(start..).unwrap_or_default();
            let mut line = line.iter_mut();
            let mut add = |byte: u16, mask: u32| {
                if let Some(to) = line.next() {
                    *to |= byte as u8 & mask as u8;
                }
            };
            let mut rest = line_bits;
            if x_bits != 0 {
                let count = rest.min(8 - x_bits);
                if row == 0 {
                    value = read();
                    shift = x_bits;
                } else if shift < count {
                    value |= read();
                    shift += 8 - count;
                } else {
                    value >>= 8;
                    shift -= count;
                }
                add(value >> shift, !(0xff << count) << (8 - count - x_bits));
                value <<= 8;
                rest -= count;
            }
            while rest >= 8 {
                value |= read();
                add(value >> shift, 0xff);
                value <<= 8;
                rest -= 8;
            }
            if rest > 0 {
                let is_read = shift < rest;
                if is_read {
                    value |= read();
                }
                add(value >> shift, 0xff00 >> rest);
                if is_read {
                    shift += 8 - rest;
                    value <<= 8;
                } else {
                    shift -= rest;
                }
            }
        }
        Ok(())
    }

    /// `tt_sbit_decoder_load_compound`: a picture made of others
    fn compound(&mut self, bytes: &[u8], place: Position, depth: u32) -> Result<(), Failure> {
        let own = self.metrics;
        let count = usize::from(u16_at(bytes, 0).ok_or(Failure::Broken)?);
        let parts = bytes.get(2..2 + 4 * count).ok_or(Failure::Broken)?;
        for part in parts.chunks_exact(4) {
            let glyph = u16_at(part, 0).unwrap_or(0);
            let [x, y] = [part[2], part[3]].map(|move_by| i32::from(move_by as i8));
            self.image(glyph.into(), (place.0 + x, place.1 + y), depth + 1)?;
        }
        self.metrics = own.map(|own| Metrics {
            width: self.bitmap.width as u8,
            height: self.bitmap.height as u8,
            ..own
        });
        Ok(())
    }

    /// `tt_sbit_decoder_load_png` and `Load_SBit_Png`
    fn png(&mut self, bytes: &[u8], metrics: Metrics, place: Position) -> Result<(), Failure> {
        let broken = Failure::Broken;
        let size = size_at(bytes, 0).ok_or(broken)?;
        let png = bytes[4..].get(..size).ok_or(broken)?;
        let (x, y) = self.start_of(metrics, place)?;
        if !self.bitmap.is_color() {
            return Err(broken);
        }
        let own_size = (u32::from(metrics.width), u32::from(metrics.height));
        if png::glyph_size(png).ok_or(broken)? != own_size {
            // Sic: this is no error, the place stays empty.
            return Ok(());
        }
        let pixels = png::read_glyph(png).ok_or(broken)?;
        let line_size = usize::from(metrics.width) * 4;
        let pitch = self.bitmap.pitch();
        for (row, line) in pixels.chunks_exact(line_size.max(1)).enumerate() {
            let start = (y + row) * pitch + x * 4;
            let to = self.bitmap.bytes.get_mut(start..start + line_size);
            to.ok_or(broken)?.copy_from_slice(line);
        }
        Ok(())
    }
}

/// Pictures that all have the same size
fn place(format: u16, first: u32, size: usize, number: usize) -> Option<(u16, usize, usize)> {
    let start = (first as usize).saturating_add(size.saturating_mul(number));
    Some((format, start, size))
}
