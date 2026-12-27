//! Instructions that move points by a distance, or make small changes for one size

use super::super::math::{Point, mul_fix};
use super::state::{FINISHED, ON_CURVE, TOUCHED_Y, touch};
use super::{Broken, GLYPH, Interpreter, TWILIGHT};

impl Interpreter<'_> {
    /// `Compute_Point_Displacement`: how far a reference point was moved, and which one it is
    fn displacement(&self, code: u8) -> Option<(Point, usize, usize)> {
        let (zone, point) = if code & 1 != 0 {
            (self.zone0, self.graphics.rp1)
        } else {
            (self.zone1, self.graphics.rp2)
        };
        let point = usize::from(point);
        let moved = self
            .current(zone, point)?
            .minus(self.original(zone, point)?);
        let distance = self.projection.of(moved);
        let vector = self.movement.vector;
        let way = Point {
            x: mul_fix(distance, vector.x),
            y: mul_fix(distance, vector.y),
        };
        Some((way, zone, point))
    }

    /// `Move_Zp2_Point`
    fn shift_in_zone2(&mut self, point: usize, way: Point) {
        let freedom = self.graphics.freedom;
        let way = self.allowed(Point {
            x: if freedom.x != 0 { way.x } else { 0 },
            y: if freedom.y != 0 { way.y } else { 0 },
        });
        self.shift(
            self.zone2,
            point,
            way,
            touch(freedom.x != 0, freedom.y != 0),
        );
    }

    /// `Ins_SHP`: moves points like the reference point.
    pub(super) fn shift_points(&mut self, code: u8) -> Result<(), Broken> {
        let Some(count) = self.begin_repeat()? else {
            return Ok(());
        };
        // FreeType does not set the repeat back here.
        let Some((way, ..)) = self.displacement(code) else {
            return Ok(());
        };
        for _ in 0..count {
            let point = self.next_argument() as u32 as usize;
            self.shift_in_zone2(point, way);
        }
        self.graphics.repeat = 1;
        Ok(())
    }

    /// `Ins_SHC`: the same with all points of a contour
    pub(super) fn shift_contour(&mut self, code: u8) -> Result<(), Broken> {
        let contour = usize::from(self.argument(0) as u16);
        let Some(zone) = self.zones.get(self.zone2) else {
            return Ok(());
        };
        let end_of = |contour: usize| {
            let end = zone.ends.get(contour).copied().map(usize::from)?;
            (end + 1).checked_sub(zone.first_point)
        };
        let points = match contour.checked_sub(1) {
            None if self.zone2 == TWILIGHT => Some((0, zone.len())),
            None => end_of(0).map(|end| (0, end)),
            Some(before) => end_of(before).zip(end_of(contour)),
        };
        let Some((start, end)) = points else {
            return Ok(());
        };
        let Some((way, zone, reference)) = self.displacement(code) else {
            return Ok(());
        };
        self.work.take(end.saturating_sub(start))?;
        for point in start..end {
            if (zone, reference) != (self.zone2, point) {
                self.shift_in_zone2(point, way);
            }
        }
        Ok(())
    }

    /// `Ins_SHZ`: the same with all points of a zone, but they do not count as touched.
    pub(super) fn shift_zone(&mut self, code: u8) -> Result<(), Broken> {
        let (shifted, phantoms) = match self.argument(0) as i32 {
            0 => (TWILIGHT, 0),
            1 => (GLYPH, 4),
            _ => return Ok(()),
        };
        let Some((way, zone, reference)) = self.displacement(code) else {
            return Ok(());
        };
        let way = self.allowed(way);
        if let Some(points) = self.zones.get_mut(shifted) {
            let count = points.len().saturating_sub(phantoms);
            self.work.take(count)?;
            for (index, point) in points.current.iter_mut().take(count).enumerate() {
                if (zone, reference) != (shifted, index) {
                    *point = point.plus(way);
                }
            }
        }
        Ok(())
    }

    /// `Ins_SHPIX`: moves points by a distance in pixels.
    pub(super) fn shift_by_pixels(&mut self) -> Result<(), Broken> {
        let way = self.in_freedom(self.argument(0));
        let Some(count) = self.begin_repeat()? else {
            return Ok(());
        };
        let is_twilight = [self.zone0, self.zone1, self.zone2].contains(&TWILIGHT);
        for _ in 0..count {
            let point = self.next_argument() as u32 as usize;
            if self.compatibility == 0 || is_twilight || self.may_adjust(self.zone2, point) {
                self.shift_in_zone2(point, way);
            }
        }
        self.graphics.repeat = 1;
        Ok(())
    }

    /// With `backward_compatibility`, only points that were moved up or down before can get
    /// small changes for a single size.
    fn may_adjust(&mut self, zone: usize, point: usize) -> bool {
        if self.compatibility == FINISHED {
            return false;
        }
        let is_up = self.task.is_composite && self.graphics.freedom.y != 0;
        is_up
            || self
                .tag(zone, point)
                .is_some_and(|tag| *tag & TOUCHED_Y != 0)
    }

    /// `Ins_DELTAP`: moves points at one size only.
    pub(super) fn move_for_size(&mut self, more: i64) -> Result<(), Broken> {
        self.for_size(more, |interpreter, point, distance| {
            let point = usize::from(point as u16);
            let zone = interpreter.zone0;
            if interpreter.compatibility == 0 || interpreter.may_adjust(zone, point) {
                interpreter.move_point(zone, point, distance);
            }
        })
    }

    /// `Ins_DELTAC`: changes distances in the table at one size only.
    pub(super) fn change_for_size(&mut self, more: i64) -> Result<(), Broken> {
        self.for_size(more, |interpreter, index, distance| {
            let distance = interpreter.for_control_values(distance);
            interpreter.set_control_value(index, |value| value.wrapping_add(distance));
        })
    }

    /// Takes pairs from the stack: what to change, and a byte with the size and the distance.
    fn for_size(&mut self, more: i64, change: impl Fn(&mut Self, i64, i64)) -> Result<(), Broken> {
        let count = usize::try_from(self.argument(0)).unwrap_or(usize::MAX);
        let count = count.min(self.top / 2);
        self.top -= 2 * count;
        self.work.take(count)?;
        let size = self.ppem() - i64::from(self.graphics.delta_base) - more;
        if !(0..16).contains(&size) {
            return Ok(());
        }
        for _ in 0..count {
            let target = self.next_argument();
            let exception = self.next_argument();
            if (exception >> 4) & 15 == size {
                let step = (exception & 15) - 8;
                let step = if step >= 0 { step + 1 } else { step };
                let distance = step * (1 << (6 - self.graphics.delta_shift.min(6)));
                change(self, target, distance);
            }
        }
        Ok(())
    }

    /// `Ins_FLIPPT`: a point on the curve becomes a control point and the other way round.
    pub(super) fn flip_points(&mut self) -> Result<(), Broken> {
        let Some(count) = self.begin_repeat()? else {
            return Ok(());
        };
        self.graphics.repeat = 1;
        if self.compatibility == FINISHED {
            return Ok(());
        }
        for _ in 0..count {
            let point = usize::from(self.next_argument() as u16);
            if let Some(tag) = self.tag(GLYPH, point) {
                *tag ^= ON_CURVE;
            }
        }
        Ok(())
    }

    /// `Ins_FLIPRGON`, `Ins_FLIPRGOFF`
    pub(super) fn flip_range(&mut self, is_on: bool) -> Result<(), Broken> {
        let last = usize::from(self.argument(1) as u16);
        let first = usize::from(self.argument(0) as u16);
        if self.compatibility == FINISHED {
            return Ok(());
        }
        let zone = self.zones.get_mut(GLYPH);
        let tags = zone.and_then(|zone| zone.tags.get_mut(first..=last));
        let tags = tags.unwrap_or_default();
        self.work.take(tags.len())?;
        for tag in tags {
            *tag = if is_on {
                *tag | ON_CURVE
            } else {
                *tag & !ON_CURVE
            };
        }
        Ok(())
    }
}
