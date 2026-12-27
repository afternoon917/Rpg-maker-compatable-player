//! How instructions get at the points, and those that take a direction or a place from them

use super::super::math::{Point, mul_div, mul_fix, mul_fix14, normalize};
use super::state::{FINISHED, TOUCHED_X, TOUCHED_Y, touch};
use super::{Broken, Interpreter, TWILIGHT};

/// A zone and a point in it
pub(super) type Place = (usize, usize);

impl Interpreter<'_> {
    #[inline]
    pub(super) fn current(&self, zone: usize, point: usize) -> Option<Point> {
        self.zones.get(zone)?.current.get(point).copied()
    }

    #[inline]
    pub(super) fn original(&self, zone: usize, point: usize) -> Option<Point> {
        self.zones.get(zone)?.original.get(point).copied()
    }

    pub(super) fn unscaled(&self, zone: usize, point: usize) -> Option<Point> {
        self.zones.get(zone)?.unscaled.get(point).copied()
    }

    pub(super) fn has_point(&self, zone: usize, point: usize) -> bool {
        self.zones.get(zone).is_some_and(|zone| point < zone.len())
    }

    pub(super) fn set_current(&mut self, zone: usize, point: usize, place: Point) {
        let zone = self.zones.get_mut(zone);
        if let Some(current) = zone.and_then(|zone| zone.current.get_mut(point)) {
            *current = place;
        }
    }

    pub(super) fn set_original(&mut self, zone: usize, point: usize, place: Point) {
        let zone = self.zones.get_mut(zone);
        if let Some(original) = zone.and_then(|zone| zone.original.get_mut(point)) {
            *original = place;
        }
    }

    pub(super) fn tag(&mut self, zone: usize, point: usize) -> Option<&mut u8> {
        self.zones.get_mut(zone)?.tags.get_mut(point)
    }

    #[inline]
    pub(super) fn shift(&mut self, zone: usize, point: usize, way: Point, tag: u8) {
        if let Some(zone) = self.zones.get_mut(zone)
            && let (Some(current), Some(tags)) =
                (zone.current.get_mut(point), zone.tags.get_mut(point))
        {
            *current = current.plus(way);
            *tags |= tag;
        }
    }

    /// `func_move`
    #[inline]
    pub(super) fn move_point(&mut self, zone: usize, point: usize, distance: i64) {
        let (mut way, tag) = self.movement.of(distance);
        if self.compatibility != 0
            && (self.movement.is_along_axis() || self.graphics.projection.y != 0)
        {
            way = self.allowed(way);
        }
        self.shift(zone, point, way, tag);
    }

    /// `backward_compatibility`: points only move up and down, and not at all in the end.
    pub(super) fn allowed(&self, way: Point) -> Point {
        match self.compatibility {
            0 => way,
            FINISHED => Point::default(),
            _ => Point { x: 0, y: way.y },
        }
    }

    /// A distance in the direction in which points are moved
    pub(super) fn in_freedom(&self, distance: i64) -> Point {
        Point {
            x: mul_fix14(distance, self.graphics.freedom.x),
            y: mul_fix14(distance, self.graphics.freedom.y),
        }
    }

    /// `Ins_SxVTL`: the line for `SPVTL` and `SFVTL`
    pub(super) fn line(&self, code: u8) -> Option<Point> {
        let (first, second) = (self.argument(1) as u16, self.argument(0) as u16);
        let start = self.current(self.zone2, first.into())?;
        let end = self.current(self.zone1, second.into())?;
        Some(direction(start, end, &mut (code & 1 != 0)))
    }

    /// `Ins_SDPVTL`
    pub(super) fn set_directions_to_line(&mut self, code: u8) {
        let first = usize::from(self.argument(1) as u16);
        let second = usize::from(self.argument(0) as u16);
        let points = self
            .original(self.zone2, first)
            .zip(self.original(self.zone1, second))
            .zip(self.current(self.zone2, first))
            .zip(self.current(self.zone1, second));
        let Some((((old_start, old_end), start), end)) = points else {
            return;
        };
        let mut is_turned = code & 1 != 0;
        let line = direction(old_start, old_end, &mut is_turned);
        if let Some(dual) = normalize(line.x, line.y) {
            self.graphics.dual = dual;
        }
        let line = direction(start, end, &mut is_turned);
        if let Some(projection) = normalize(line.x, line.y) {
            self.graphics.projection = projection;
        }
        self.update_directions();
    }

    /// `Ins_ISECT`: moves a point to where two lines cross.
    pub(super) fn move_to_crossing(&mut self) {
        let [point, a0, a1, b0, b1] =
            [0, 1, 2, 3, 4].map(|index| usize::from(self.argument(index) as u16));
        let lines = self
            .current(self.zone1, a0)
            .zip(self.current(self.zone1, a1))
            .zip(self.current(self.zone0, b0))
            .zip(self.current(self.zone0, b1));
        let Some((((a0, a1), b0), b1)) = lines else {
            return;
        };
        if !self.has_point(self.zone2, point) {
            return;
        }
        let (a, b, between) = (a1.minus(a0), b1.minus(b0), b0.minus(a0));
        let sum = |x: i64, x_factor: i64, y: i64, y_factor: i64| {
            mul_div(x, x_factor, 64).wrapping_add(mul_div(y, y_factor, 64))
        };
        let discriminant = sum(a.x, b.y.wrapping_neg(), a.y, b.x);
        let dot = sum(a.x, b.x, a.y, b.y);
        let place = if discriminant.wrapping_abs().wrapping_mul(19) > dot.wrapping_abs() {
            let value = sum(between.x, b.y.wrapping_neg(), between.y, b.x);
            a0.plus(Point {
                x: mul_div(value, a.x, discriminant),
                y: mul_div(value, a.y, discriminant),
            })
        } else {
            // Almost parallel
            let all = a0.plus(a1).plus(b0.plus(b1));
            Point {
                x: all.x / 4,
                y: all.y / 4,
            }
        };
        self.set_current(self.zone2, point, place);
        if let Some(tag) = self.tag(self.zone2, point) {
            *tag |= TOUCHED_X | TOUCHED_Y;
        }
    }

    /// `Ins_ALIGNPTS`: moves two points towards each other.
    pub(super) fn align_two(&mut self) {
        let first = usize::from(self.argument(0) as u16);
        let second = usize::from(self.argument(1) as u16);
        let (Some(a), Some(b)) = (
            self.current(self.zone1, first),
            self.current(self.zone0, second),
        ) else {
            return;
        };
        let distance = self.projection.of(b.minus(a)) / 2;
        self.move_point(self.zone1, first, distance);
        self.move_point(self.zone0, second, distance.wrapping_neg());
    }

    /// `Ins_UTP`
    pub(super) fn untouch(&mut self) {
        let point = usize::from(self.argument(0) as u16);
        let freedom = self.graphics.freedom;
        if let Some(tag) = self.tag(self.zone0, point) {
            *tag &= !touch(freedom.x != 0, freedom.y != 0);
        }
    }

    /// `Ins_GC`: where a point is
    pub(super) fn read_coordinate(&mut self, code: u8) {
        let point = usize::try_from(self.argument(0)).unwrap_or(usize::MAX);
        let coordinate = if code & 1 != 0 {
            self.original(self.zone2, point).map(|at| self.dual.of(at))
        } else {
            self.current(self.zone2, point)
                .map(|at| self.projection.of(at))
        };
        self.put(0, coordinate.unwrap_or(0));
    }

    /// `Ins_SCFS`
    pub(super) fn set_coordinate(&mut self) {
        let point = usize::from(self.argument(0) as u16);
        let Some(current) = self.current(self.zone2, point) else {
            return;
        };
        let old = self.projection.of(current);
        self.move_point(self.zone2, point, self.argument(1).wrapping_sub(old));
        if self.zone2 == TWILIGHT
            && let Some(moved) = self.current(self.zone2, point)
        {
            self.set_original(self.zone2, point, moved);
        }
    }

    /// `Ins_MD`: the distance of two points
    pub(super) fn measure(&mut self, code: u8) {
        let first = usize::from(self.argument(0) as u16);
        let second = usize::from(self.argument(1) as u16);
        let distance = if code & 1 != 0 {
            self.current_distance((self.zone0, first), (self.zone1, second))
        } else {
            self.original_distance((self.zone0, first), (self.zone1, second))
        };
        self.put(0, distance.unwrap_or(0));
    }

    pub(super) fn current_distance(&self, end: Place, start: Place) -> Option<i64> {
        let end = self.current(end.0, end.1)?;
        Some(
            self.projection
                .of(end.minus(self.current(start.0, start.1)?)),
        )
    }

    /// Before the program. More exact than the scaled points, except in the twilight zone.
    pub(super) fn original_distance(&self, end: Place, start: Place) -> Option<i64> {
        let is_twilight = self.zone0 == TWILIGHT || self.zone1 == TWILIGHT;
        let distance = self.proportion(end, start, is_twilight)?;
        let (x_scale, y_scale) = self.task.zone_scale;
        Some(if is_twilight || x_scale != y_scale {
            distance
        } else {
            mul_fix(distance, x_scale)
        })
    }

    /// Distance before the program, in any unit
    pub(super) fn proportion(&self, end: Place, start: Place, is_twilight: bool) -> Option<i64> {
        if is_twilight {
            let end = self.original(end.0, end.1)?;
            return Some(self.dual.of(end.minus(self.original(start.0, start.1)?)));
        }
        let way = self
            .unscaled(end.0, end.1)?
            .minus(self.unscaled(start.0, start.1)?);
        let (x_scale, y_scale) = self.task.zone_scale;
        Some(if x_scale == y_scale {
            self.dual.of(way)
        } else {
            self.dual.of(way.scaled(x_scale, y_scale))
        })
    }

    /// The number of points for an instruction that uses `SLOOP`. `None` if the stack does not
    /// have so many: then the instruction does nothing.
    pub(super) fn begin_repeat(&mut self) -> Result<Option<usize>, Broken> {
        let count = self.graphics.repeat as usize;
        let Some(top) = self.top.checked_sub(count) else {
            self.graphics.repeat = 1;
            return Ok(None);
        };
        self.top = top;
        self.work.take(count)?;
        Ok(Some(count))
    }
}

/// From one point to another, or turned by 90 degrees. If both are at the same place, it is the
/// x axis, and not turned any more.
fn direction(start: Point, end: Point, is_turned: &mut bool) -> Point {
    let mut way = end.minus(start);
    if way == Point::default() {
        way.x = 0x4000;
        *is_turned = false;
    }
    if *is_turned {
        Point {
            x: way.y.wrapping_neg(),
            y: way.x,
        }
    } else {
        way
    }
}
