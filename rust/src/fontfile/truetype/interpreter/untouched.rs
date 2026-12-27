//! `Ins_IUP`: moves the points that no instruction has placed, between their neighbours on the
//! contour that were placed

use super::super::math::{Point, div_fix, mul_fix};
use super::state::{FINISHED, TOUCHED_X, TOUCHED_Y};
use super::{Broken, GLYPH, Interpreter, Zone};

impl Interpreter<'_> {
    pub(super) fn move_untouched(&mut self, is_x: bool) -> Result<(), Broken> {
        match self.compatibility {
            0 => {}
            FINISHED => return Ok(()),
            _ => self.compatibility |= if is_x { 2 } else { 1 },
        }
        let zone = &mut self.zones[GLYPH];
        self.work.take(zone.len())?;
        if is_x {
            move_untouched(zone, TOUCHED_X, |point| &mut point.x);
        } else {
            move_untouched(zone, TOUCHED_Y, |point| &mut point.y);
        }
        Ok(())
    }
}

/// `part` is x or y.
#[inline(always)]
fn move_untouched(zone: &mut Zone, tag: u8, part: impl Fn(&mut Point) -> &mut i64 + Copy) {
    let mut first = 0;
    for &end in zone.ends {
        let end = (usize::from(end) + 1).saturating_sub(zone.first_point);
        let end = end.min(zone.current.len());
        let Some(tags) = zone.tags.get(first..end) else {
            continue;
        };
        let mut placed = (first..end)
            .zip(tags)
            .filter(|(_, tags)| **tags & tag != 0)
            .map(|(index, _)| index);
        let Some(start) = placed.next() else {
            first = end;
            continue;
        };
        let mut contour = Contour {
            original: zone.original,
            current: zone.current,
            unscaled: zone.unscaled,
            part,
        };
        let mut last = start;
        for next in placed {
            contour.interpolate(last + 1, next, last, next);
            last = next;
        }
        if last == start {
            contour.shift(first, end, start);
        } else {
            contour.interpolate(last + 1, end, last, start);
            contour.interpolate(first, start, last, start);
        }
        first = end;
    }
}

/// `IUP_WorkerRec`
struct Contour<'a, Part> {
    original: &'a [Point],
    current: &'a mut [Point],
    unscaled: &'a [Point],
    part: Part,
}

impl<Part: Fn(&mut Point) -> &mut i64> Contour<'_, Part> {
    fn read(&self, points: &[Point], index: usize) -> i64 {
        let mut point = points.get(index).copied().unwrap_or_default();
        *(self.part)(&mut point)
    }

    /// `iup_worker_shift_`: all points go the same way as the only one that was placed.
    fn shift(&mut self, start: usize, end: usize, reference: usize) {
        let way = self
            .read(self.current, reference)
            .wrapping_sub(self.read(self.original, reference));
        for (index, point) in (start..).zip(self.current.get_mut(start..end).unwrap_or_default()) {
            if index != reference {
                let value = (self.part)(point);
                *value = value.wrapping_add(way);
            }
        }
    }

    /// `iup_worker_interpolate_`: points that were between the two references stay in
    /// proportion, others move like the nearer one.
    fn interpolate(&mut self, start: usize, end: usize, first: usize, second: usize) {
        if start >= end {
            return;
        }
        let (mut low, mut high) = (first, second);
        if self.read(self.unscaled, low) > self.read(self.unscaled, high) {
            (low, high) = (high, low);
        }
        let place = |index| {
            (
                self.read(self.unscaled, index),
                self.read(self.original, index),
                self.read(self.current, index),
            )
        };
        let (low_unscaled, low_original, low_current) = place(low);
        let (high_unscaled, high_original, high_current) = place(high);
        let low_way = low_current.wrapping_sub(low_original);
        let high_way = high_current.wrapping_sub(high_original);
        let is_flat = low_current == high_current || low_unscaled == high_unscaled;
        let scale = if is_flat {
            0
        } else {
            div_fix(
                high_current.wrapping_sub(low_current),
                high_unscaled.wrapping_sub(low_unscaled),
            )
        };
        let (Some(current), Some(original), Some(unscaled)) = (
            self.current.get_mut(start..end),
            self.original.get(start..end),
            self.unscaled.get(start..end),
        ) else {
            return;
        };
        for ((point, mut original), mut unscaled) in current
            .iter_mut()
            .zip(original.iter().copied())
            .zip(unscaled.iter().copied())
        {
            let value = *(self.part)(&mut original);
            *(self.part)(point) = if value <= low_original {
                value.wrapping_add(low_way)
            } else if value >= high_original {
                value.wrapping_add(high_way)
            } else {
                // The scale is 0 if both are at the same place.
                let from_low = (self.part)(&mut unscaled).wrapping_sub(low_unscaled);
                low_current.wrapping_add(mul_fix(from_low, scale))
            };
        }
    }
}
