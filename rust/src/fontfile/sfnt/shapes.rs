//! What the crate skrifa needs and gives: tables of the file without a copy, and outlines

use super::FileBytes;
use crate::fontfile::{Outline, PointKind};
use skrifa::font::{Blob, Font, Source};
use skrifa::{DrawMemory, GlyphId, PathSink, ScalerFont};
use std::ops::Range;
use std::sync::Arc;

type Tag = [u8; 4];

/// A table of the file
struct Part {
    file: FileBytes,
    range: Range<usize>,
}

impl AsRef<[u8]> for Part {
    fn as_ref(&self) -> &[u8] {
        let file = (*self.file).as_ref();
        file.get(self.range.clone()).unwrap_or_default()
    }
}

/// The crate gets only the tables that FreeType uses, from where FreeType finds them. `made` is
/// for tables that are not in the file.
pub fn font(
    file: &FileBytes,
    tables: impl IntoIterator<Item = (Tag, Range<usize>)>,
    made: impl IntoIterator<Item = (Tag, Vec<u8>)>,
) -> Option<Font> {
    let part = |(tag, range)| {
        let file = file.clone();
        (tag, Blob::Shared(Arc::new(Part { file, range })))
    };
    let mut tables: Vec<(Tag, Blob)> = tables.into_iter().map(part).collect();
    let made = made.into_iter();
    tables.extend(made.map(|(tag, bytes)| (tag, Blob::from(bytes))));
    let find = move |tag: skrifa::Tag| {
        let found = tables.iter().find(|(other, _)| *other == tag.to_be_bytes());
        found.map(|(_, blob)| blob.clone())
    };
    let find: Arc<dyn Fn(skrifa::Tag) -> Option<Blob> + Send + Sync> = Arc::new(find);
    Font::new(Source::from(find), 0)
}

/// An outline at the size of a [`ScalerFont`]
pub struct Shape {
    pub outline: Outline,
    /// `FT_OUTLINE_OVERLAP`
    pub has_overlaps: bool,
    /// 64 for each pixel
    pub advance: i32,
}

/// `None` if the glyph has mistakes.
pub fn load(scaler: &ScalerFont, glyph: u32) -> Option<Shape> {
    let mut path = Path::default();
    let glyph = scaler.outline(GlyphId::new(glyph))?;
    let metrics = glyph.draw(DrawMemory::Scratch, &mut path).ok()?;
    path.close();
    Some(Shape {
        outline: path.0,
        has_overlaps: metrics.has_overlaps,
        advance: to_grid(metrics.h_advance.unwrap_or(0.0)),
    })
}

pub fn to_grid(position: f32) -> i32 {
    (position * 64.0).round() as i32
}

/// `FT_GlyphLoader`, filled as by `cff_builder_close_contour`
#[derive(Default)]
struct Path(Outline);

impl Path {
    fn add(&mut self, x: f32, y: f32, kind: PointKind) {
        self.0.points.push((to_grid(x), to_grid(y)));
        self.0.kinds.push(kind);
    }
}

impl PathSink for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.add(x, y, PointKind::On);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y, PointKind::On);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.add(x1, y1, PointKind::Conic);
        self.add(x, y, PointKind::On);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.add(x1, y1, PointKind::Cubic);
        self.add(x2, y2, PointKind::Cubic);
        self.add(x, y, PointKind::On);
    }

    fn close(&mut self) {
        let outline = &mut self.0;
        let first = outline.ends.last().map_or(0, |&end| usize::from(end) + 1);
        let last = outline.points.len();
        if last <= first {
            return;
        }
        let is_twice = last > 1 && outline.points[first] == outline.points[last - 1];
        let last = if is_twice { last - 1 } else { last };
        // A single point is no contour.
        let last = if last <= first + 1 { first } else { last };
        outline.points.truncate(last);
        outline.kinds.truncate(last);
        // `FT_GLYPHLOADER_CHECK_POINTS` refuses more points. Here the rest is left out.
        if last > first
            && let Ok(end) = u16::try_from(last - 1)
        {
            outline.ends.push(end);
        }
    }
}

/// Takes away the points that the crate adds in the middle between two control points.
/// FreeType adds them later, after it moved the outline, and there they are rounded in another
/// way. `original` is the same glyph with the points of the font, at any size.
pub fn without_middles(outline: &Outline, original: &Outline) -> Option<Outline> {
    let mut result = Outline::default();
    let (mut first, mut first_original) = (0, 0);
    for (&end, &end_original) in outline.ends.iter().zip(&original.ends) {
        let (end, end_original) = (usize::from(end) + 1, usize::from(end_original) + 1);
        let is_added = added(original.kinds.get(first_original..end_original)?);
        // The last point is not there twice if it is the same as the first.
        if !(end - first..=end - first + 1).contains(&is_added.len()) {
            return None;
        }
        for (number, is_added) in (first..end).zip(is_added) {
            if !is_added {
                result.points.push(*outline.points.get(number)?);
                result.kinds.push(*outline.kinds.get(number)?);
            }
        }
        result.ends.push(result.points.len().checked_sub(1)? as u16);
        (first, first_original) = (end, end_original);
    }
    (outline.ends.len() == original.ends.len()).then_some(result)
}

/// For each point of a contour as the crate gives it: if the crate added the point
fn added(kinds: &[PointKind]) -> Vec<bool> {
    let is_control = |kind: &PointKind| *kind != PointKind::On;
    let (start, rest) = match kinds {
        [first, rest @ ..] if !is_control(first) => (false, rest),
        [rest @ .., last] if !is_control(last) => (false, rest),
        _ => (true, kinds),
    };
    let mut list = vec![start];
    for (number, kind) in rest.iter().enumerate() {
        list.push(false);
        if is_control(kind) && rest.get(number + 1).is_some_and(is_control) {
            list.push(true);
        }
    }
    list
}
