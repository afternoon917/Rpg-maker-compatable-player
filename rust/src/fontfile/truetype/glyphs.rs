//! Reads glyphs and puts them together from their parts (`ttgload.c`)

use super::Graphics;
use super::interpreter::{Broken, Machine, ON_CURVE, Owner, Programs, TOUCHED_X, TOUCHED_Y};
use super::interpreter::{Task, Work, Zone};
use super::math::{self, Point, hypot, mul_fix};
use super::scaling::Scaling;
use super::tables::{Bearings, Locations, Tables, i16_at, u16_at};

/// `load_truetype_glyph`: how deep parts can have parts
const MAX_DEPTH: usize = 100;
/// `FT_OUTLINE_POINTS_MAX`
const MAX_POINTS: usize = 0xffff;
/// Points at the end of each glyph that stand for its edges: left, right, top, bottom
const PHANTOMS: usize = 4;

/// `TT_LoaderRec`
pub struct Loader<'a> {
    pub tables: &'a Tables<'a>,
    pub locations: &'a Locations,
    pub bearings: &'a Bearings,
    pub scaling: Scaling,
    pub machine: &'a mut Machine,
    /// `size->GS`
    pub graphics: Graphics,
    pub is_hinted: bool,
    pub work: Work,
    pub shape: Shape,
}

/// The glyph so far, with buffers for the program
#[derive(Default)]
pub struct Shape {
    pub points: Vec<Point>,
    /// `FT_CURVE_TAG`s of the points. Those behind the last point are from earlier glyphs. The
    /// phantom points get them, as in FreeType.
    pub tags: Vec<u8>,
    pub ends: Vec<u16>,
    /// Bits 5 to 7 of `tags[0]` of each part that has a program: how the rasterizer draws thin
    /// lines from this contour on
    pub modes: Vec<(u16, u8)>,
    /// `pp1` to `pp4`
    pub phantoms: [Point; PHANTOMS],
    original: Vec<Point>,
    unscaled: Vec<Point>,
    /// `composites`: the glyphs that the current one is a part of
    parents: Vec<u32>,
}

impl Shape {
    pub fn clear(&mut self) {
        self.points.clear();
        self.ends.clear();
        self.modes.clear();
        self.parents.clear();
    }

    fn make_room(&mut self, points: usize) {
        if self.tags.len() < points {
            self.tags.resize(points, 0);
        }
    }
}

/// Bits in front of each part of a glyph
mod part {
    pub const HAS_WORDS: u16 = 1;
    pub const HAS_OFFSET: u16 = 2;
    pub const IS_ROUNDED: u16 = 4;
    pub const HAS_SCALE: u16 = 8;
    pub const HAS_MORE: u16 = 0x20;
    pub const HAS_TWO_SCALES: u16 = 0x40;
    pub const HAS_MATRIX: u16 = 0x80;
    pub const HAS_PROGRAM: u16 = 0x100;
    pub const GIVES_METRICS: u16 = 0x200;
    pub const HAS_SCALED_OFFSET: u16 = 0x800;
}

/// `FT_SubGlyph`
struct Part {
    flags: u16,
    glyph: u32,
    /// An offset, or the numbers of two points that are to be at the same place
    arguments: (i32, i32),
    /// xx, yx, xy, yy; 0x10000 is 1. `None`: it only has an offset.
    matrix: Option<[i64; 4]>,
}

/// Reads the data of a glyph.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, Broken> {
        let byte = self.bytes.get(self.at).copied().ok_or(Broken)?;
        self.at += 1;
        Ok(byte)
    }

    fn word(&mut self) -> Result<u16, Broken> {
        let word = u16_at(self.bytes, self.at).ok_or(Broken)?;
        self.at += 2;
        Ok(word)
    }

    fn signed(&mut self) -> Result<i16, Broken> {
        self.word().map(|word| word as i16)
    }

    /// Coordinates are given as the way from the point before.
    fn way(&mut self, flags: u8, short: u8, same: u8) -> Result<i64, Broken> {
        let is_same = flags & same != 0;
        if flags & short != 0 {
            let way = i64::from(self.byte()?);
            Ok(if is_same { way } else { -way })
        } else if is_same {
            Ok(0)
        } else {
            self.signed().map(i64::from)
        }
    }
}

impl<'a> Loader<'a> {
    /// `load_truetype_glyph`: adds a glyph to the shape.
    pub fn glyph(&mut self, glyph: u32) -> Result<(), Broken> {
        let depth = self.shape.parents.len();
        if depth > MAX_DEPTH || glyph >= self.locations.glyphs {
            return Err(Broken);
        }
        let (start, length) = self.locations.get(self.tables, glyph);
        self.work.take(64 + length)?;
        let mut bytes: &[u8] = &[];
        let (mut contours, mut x_min, mut y_max) = (0, 0, 0);
        if length > 0 {
            let glyf = self.tables.glyf.bytes;
            bytes = glyf.get(start..start + length).ok_or(Broken)?;
            let header = bytes.get(..10).ok_or(Broken)?;
            let field = |at| i16_at(header, at).unwrap_or(0);
            contours = field(0);
            if contours != 0 {
                (x_min, y_max) = (field(2), field(8));
            }
        }
        let metrics = self.bearings.of_glyph(self.tables, glyph, y_max);
        let left = i64::from(x_min) - i64::from(metrics.left);
        let top = i64::from(y_max) + i64::from(metrics.top);
        let phantom = |x, y| Point { x, y };
        // `tt_loader_set_pp`
        self.shape.phantoms = [
            phantom(left, 0),
            phantom(left + i64::from(metrics.advance), 0),
            phantom(0, top),
            phantom(0, top - i64::from(metrics.vertical_advance)),
        ];
        if contours > 0 {
            let reader = Reader { bytes, at: 10 };
            return self.simple(reader, contours as usize);
        }
        let Scaling {
            x_scale, y_scale, ..
        } = self.scaling;
        for phantom in &mut self.shape.phantoms {
            *phantom = phantom.scaled(x_scale, y_scale);
        }
        if contours == 0 {
            return Ok(());
        }
        if self.shape.parents.contains(&glyph) {
            return Err(Broken);
        }
        self.shape.parents.push(glyph);
        self.composite(Reader { bytes, at: 10 }, start, length)?;
        self.shape.parents.pop();
        Ok(())
    }

    /// `TT_Load_Simple_Glyph`, `TT_Process_Simple_Glyph`
    fn simple(&mut self, mut reader: Reader<'a>, contours: usize) -> Result<(), Broken> {
        let shape = &mut self.shape;
        let first = shape.points.len();
        let first_contour = shape.ends.len();
        if first_contour + contours > MAX_POINTS {
            return Err(Broken);
        }
        let mut count = 0;
        for _ in 0..contours {
            let end = usize::from(reader.word()?);
            if end < count {
                return Err(Broken);
            }
            count = end + 1;
            shape.ends.push((first + end) as u16);
        }
        if first + count + PHANTOMS > MAX_POINTS {
            return Err(Broken);
        }
        let length = usize::from(reader.word()?);
        let program = reader.at..reader.at + length;
        let program = reader.bytes.get(program).ok_or(Broken)?;
        reader.at += length;

        shape.make_room(first + count + PHANTOMS);
        let tags = shape.tags.get_mut(first..first + count);
        let tags = tags.unwrap_or_default();
        let mut rest = tags.iter_mut();
        while let Some(tag) = rest.next() {
            *tag = reader.byte()?;
            if *tag & 8 != 0 {
                let times = usize::from(reader.byte()?);
                if times > rest.len() {
                    return Err(Broken);
                }
                let flags = *tag;
                rest.by_ref().take(times).for_each(|tag| *tag = flags);
            }
        }
        shape.unscaled.clear();
        let mut x = 0;
        for flags in &*tags {
            x += reader.way(*flags, 2, 0x10)?;
            shape.unscaled.push(Point { x, y: 0 });
        }
        let mut y = 0;
        for (flags, point) in tags.iter_mut().zip(&mut shape.unscaled) {
            y += reader.way(*flags, 4, 0x20)?;
            point.y = y;
            *flags &= ON_CURVE;
        }

        shape.unscaled.extend(shape.phantoms);
        let Scaling {
            x_scale, y_scale, ..
        } = self.scaling;
        let scaled = shape
            .unscaled
            .iter()
            .map(|point| point.scaled(x_scale, y_scale));
        shape.points.extend(scaled);
        self.read_phantoms();
        if self.is_hinted {
            self.hint(program, (first, first_contour), false);
        }
        self.shape.points.truncate(first + count);
        Ok(())
    }

    fn read_phantoms(&mut self) {
        if let Some(phantoms) = self.shape.points.last_chunk() {
            self.shape.phantoms = *phantoms;
        }
    }

    /// `TT_Load_Composite_Glyph`. Afterwards the reader is behind the last part.
    fn parts(&self, reader: &mut Reader<'a>) -> Result<Vec<Part>, Broken> {
        let mut parts = Vec::new();
        loop {
            let flags = reader.word()?;
            let glyph = u32::from(reader.word()?);
            if glyph >= self.locations.glyphs {
                return Err(Broken);
            }
            let is_offset = flags & part::HAS_OFFSET != 0;
            let mut argument = || {
                Ok(match (flags & part::HAS_WORDS != 0, is_offset) {
                    (true, true) => reader.signed()?.into(),
                    (true, false) => reader.word()?.into(),
                    (false, true) => (reader.byte()? as i8).into(),
                    (false, false) => reader.byte()?.into(),
                })
            };
            let arguments = (argument()?, argument()?);
            let mut factor = || reader.signed().map(|factor| i64::from(factor) * 4);
            let matrix = if flags & part::HAS_SCALE != 0 {
                let scale = factor()?;
                Some([scale, 0, 0, scale])
            } else if flags & part::HAS_TWO_SCALES != 0 {
                Some([factor()?, 0, 0, factor()?])
            } else if flags & part::HAS_MATRIX != 0 {
                Some([factor()?, factor()?, factor()?, factor()?])
            } else {
                None
            };
            parts.push(Part {
                flags,
                glyph,
                arguments,
                matrix,
            });
            if flags & part::HAS_MORE == 0 {
                return Ok(parts);
            }
        }
    }

    /// The second half of `load_truetype_glyph`
    fn composite(
        &mut self,
        mut reader: Reader<'a>,
        start: usize,
        length: usize,
    ) -> Result<(), Broken> {
        let parts = self.parts(&mut reader)?;
        let first = (self.shape.points.len(), self.shape.ends.len());
        for part in &parts {
            let phantoms = self.shape.phantoms;
            let before = self.shape.points.len();
            self.glyph(part.glyph)?;
            if part.flags & part::GIVES_METRICS == 0 {
                self.shape.phantoms = phantoms;
            }
            if self.shape.points.len() > before {
                self.place(part, first.0, before)?;
            }
        }
        let has_program = parts
            .last()
            .is_some_and(|part| part.flags & part::HAS_PROGRAM != 0);
        if self.is_hinted && has_program && self.shape.points.len() > first.0 {
            self.composite_program(start + reader.at, length, first)?;
        }
        Ok(())
    }

    /// `TT_Process_Composite_Component`: moves a part that begins at the point `before` of the
    /// glyph that begins at `start`.
    fn place(&mut self, part: &Part, start: usize, before: usize) -> Result<(), Broken> {
        let points = self.shape.points.get_mut(before..).unwrap_or_default();
        if let Some([xx, yx, xy, yy]) = part.matrix {
            for point in points {
                *point = Point {
                    x: mul_fix(point.x, xx).wrapping_add(mul_fix(point.y, xy)),
                    y: mul_fix(point.x, yx).wrapping_add(mul_fix(point.y, yy)),
                };
            }
        }
        let offset = if part.flags & part::HAS_OFFSET != 0 {
            self.offset(part)
        } else {
            let here = start + part.arguments.0 as usize;
            let there = before + part.arguments.1 as usize;
            if here >= before {
                return Err(Broken);
            }
            let point = |index| self.shape.points.get(index).copied().ok_or(Broken);
            point(here)?.minus(point(there)?)
        };
        for point in self.shape.points.get_mut(before..).unwrap_or_default() {
            *point = point.plus(offset);
        }
        Ok(())
    }

    fn offset(&self, part: &Part) -> Point {
        let mut offset = Point {
            x: part.arguments.0.into(),
            y: part.arguments.1.into(),
        };
        if let Some([xx, yx, xy, yy]) = part.matrix
            && part.flags & part::HAS_SCALED_OFFSET != 0
        {
            offset = offset.scaled(hypot(xx, xy), hypot(yy, yx));
        }
        offset = offset.scaled(self.scaling.x_scale, self.scaling.y_scale);
        if part.flags & part::IS_ROUNDED != 0 && self.is_hinted {
            offset = Point {
                x: math::round(offset.x),
                y: math::round(offset.y),
            };
        }
        offset
    }

    /// `TT_Process_Composite_Glyph`: the program for all parts together
    fn composite_program(
        &mut self,
        position: usize,
        length: usize,
        first: (usize, usize),
    ) -> Result<(), Broken> {
        let count = self.shape.points.len();
        if count + PHANTOMS > MAX_POINTS {
            return Err(Broken);
        }
        // This can be behind the end of the glyph.
        let glyf = self.tables.glyf.bytes;
        let size = usize::from(u16_at(glyf, position).ok_or(Broken)?);
        if size == 0 {
            return Ok(());
        }
        let program = position + 2..position + 2 + size;
        let program = glyf.get(program).filter(|_| size <= length).ok_or(Broken)?;
        self.shape.make_room(count + PHANTOMS);
        for tag in self.shape.tags.get_mut(first.0..count).unwrap_or_default() {
            *tag &= !(TOUCHED_X | TOUCHED_Y);
        }
        self.shape.points.extend(self.shape.phantoms);
        self.hint(program, first, true);
        self.shape.points.truncate(count);
        Ok(())
    }

    /// `TT_Hint_Glyph`: runs the program for the points and contours from `first` on. The
    /// phantom points are the last ones. A mistake in the program only ends it.
    fn hint(&mut self, program: &'a [u8], first: (usize, usize), is_composite: bool) {
        let shape = &mut self.shape;
        let end = shape.points.len();
        let current = shape.points.get_mut(first.0..).unwrap_or_default();
        if !program.is_empty() {
            shape.original.clear();
            shape.original.extend_from_slice(current);
        }
        if is_composite {
            shape.unscaled.clear();
            shape.unscaled.extend_from_slice(current);
        }
        if let Some([left, right, top, bottom]) = current.last_chunk_mut() {
            left.x = math::round(left.x);
            right.x = math::round(right.x);
            top.y = math::round(top.y);
            bottom.y = math::round(bottom.y);
        }
        if !program.is_empty() {
            let zone = Zone {
                original: &mut shape.original,
                current,
                unscaled: &shape.unscaled,
                tags: shape.tags.get_mut(first.0..end).unwrap_or_default(),
                ends: shape.ends.get(first.1..).unwrap_or_default(),
                first_point: first.0,
            };
            let task = Task {
                owner: Owner::Glyph,
                programs: Programs::new(self.tables, program),
                scaling: self.scaling,
                is_composite,
                zone_scale: if is_composite {
                    (0x10000, 0x10000)
                } else {
                    (self.scaling.x_scale, self.scaling.y_scale)
                },
                graphics: self.graphics,
                glyph_count: self.locations.glyphs,
                axes: self.tables.variation_axes,
            };
            let _ = self.machine.run(&task, zone, &mut self.work);
            if !is_composite {
                let mode = self.machine.graphics.scan_type as u8 & 7;
                shape.modes.push((first.1 as u16, mode));
            }
        }
        if self.machine.compatibility == 0 {
            self.read_phantoms();
        }
    }
}
