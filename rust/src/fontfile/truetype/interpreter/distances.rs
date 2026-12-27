//! Instructions that give points a distance from another point or from the start of the axis

use super::super::math::mul_div;
use super::points::Place;
use super::{Broken, Interpreter, TWILIGHT};

impl Interpreter<'_> {
    /// `Ins_MDAP`: sets the reference point and can round where it is.
    pub(super) fn round_point(&mut self, code: u8) {
        let point = self.argument(0) as u16;
        let Some(current) = self.current(self.zone0, point.into()) else {
            return;
        };
        let mut distance = 0;
        if code & 1 != 0 {
            let place = self.projection.of(current);
            distance = self.rounding.round(place).wrapping_sub(place);
        }
        self.move_point(self.zone0, point.into(), distance);
        self.graphics.rp0 = point;
        self.graphics.rp1 = point;
    }

    /// `Ins_MSIRP`: moves a point to a distance from the reference point.
    pub(super) fn move_to_distance(&mut self, code: u8) {
        let (point, distance) = (self.argument(0) as u16, self.argument(1));
        let index = usize::from(point);
        let reference = usize::from(self.graphics.rp0);
        if !self.has_point(self.zone1, index) || !self.has_point(self.zone0, reference) {
            return;
        }
        if self.zone1 == TWILIGHT
            && let Some(start) = self.original(self.zone0, reference)
        {
            let place = start.plus(self.movement.of(distance).0);
            self.set_original(self.zone1, index, place);
            self.set_current(self.zone1, index, place);
        }
        let old = self.current_distance((self.zone1, index), (self.zone0, reference));
        let change = distance.wrapping_sub(old.unwrap_or(0));
        self.move_point(self.zone1, index, change);
        self.graphics.rp1 = self.graphics.rp0;
        self.graphics.rp2 = point;
        if code & 1 != 0 {
            self.graphics.rp0 = point;
        }
    }

    /// `Ins_MIAP`: moves a point to a place from the table of distances.
    pub(super) fn move_to_control_value(&mut self, code: u8) {
        let point = self.argument(0) as u16;
        self.move_to_value(code, point.into());
        self.graphics.rp0 = point;
        self.graphics.rp1 = point;
    }

    fn move_to_value(&mut self, code: u8, point: usize) {
        if !self.has_point(self.zone0, point) {
            return;
        }
        let Some(mut distance) = self.control_value(self.argument(1)) else {
            return;
        };
        if self.zone0 == TWILIGHT {
            let place = self.in_freedom(distance);
            self.set_original(TWILIGHT, point, place);
            self.set_current(TWILIGHT, point, place);
        }
        let current = self.current(self.zone0, point).unwrap_or_default();
        let old = self.projection.of(current);
        if code & 1 != 0 {
            let difference = distance.wrapping_sub(old).wrapping_abs();
            if difference > self.graphics.control_value_cut_in {
                distance = old;
            }
            distance = self.rounding.round(distance);
        }
        self.move_point(self.zone0, point, distance.wrapping_sub(old));
    }

    /// `Ins_MDRP`: gives a point its original distance from the reference point again.
    pub(super) fn move_relative(&mut self, code: u8) {
        let point = self.argument(0) as u16;
        let at = (self.zone1, usize::from(point));
        let reference = (self.zone0, usize::from(self.graphics.rp0));
        if let Some(mut original) = self.original_distance(at, reference) {
            let (value, cut_in) = (
                self.graphics.single_width_value,
                self.graphics.single_width_cut_in,
            );
            if cut_in > 0
                && original < value.wrapping_add(cut_in)
                && original > value.wrapping_sub(cut_in)
            {
                original = if original >= 0 {
                    value
                } else {
                    value.wrapping_neg()
                };
            }
            self.move_apart(code, at, reference, original, original);
        }
        self.set_references(code, point);
    }

    /// The end of `Ins_MDRP` and `Ins_MIRP`: rounds the distance and keeps it from getting too
    /// small.
    fn move_apart(
        &mut self,
        code: u8,
        point: Place,
        reference: Place,
        distance: i64,
        original: i64,
    ) {
        let old = self.current_distance(point, reference).unwrap_or(0);
        let mut distance = distance;
        if code & 4 != 0 {
            distance = self.rounding.round(distance);
        }
        if code & 8 != 0 {
            let minimum = self.graphics.minimum_distance;
            distance = if original >= 0 {
                distance.max(minimum)
            } else {
                distance.min(minimum.wrapping_neg())
            };
        }
        self.move_point(point.0, point.1, distance.wrapping_sub(old));
    }

    fn set_references(&mut self, code: u8, point: u16) {
        self.graphics.rp1 = self.graphics.rp0;
        self.graphics.rp2 = point;
        if code & 16 != 0 {
            self.graphics.rp0 = point;
        }
    }

    /// `Ins_MIRP`: the same with a distance from the table
    pub(super) fn move_relative_to_control_value(&mut self, code: u8) {
        let point = self.argument(0) as u16;
        self.move_by_value(code, point.into());
        self.set_references(code, point);
    }

    fn move_by_value(&mut self, code: u8, point: usize) {
        let reference = usize::from(self.graphics.rp0);
        if !self.has_point(self.zone1, point) || !self.has_point(self.zone0, reference) {
            return;
        }
        // The index -1 stands for 0.
        let value = match self.argument(1) {
            -1 => Some(0),
            index => self.control_value(index),
        };
        let Some(mut distance) = value else { return };
        let single = self.graphics.single_width_value;
        let difference = distance.wrapping_sub(single).wrapping_abs();
        if difference < self.graphics.single_width_cut_in {
            distance = if distance >= 0 {
                single
            } else {
                single.wrapping_neg()
            };
        }
        if self.zone1 == TWILIGHT {
            let start = self.original(self.zone0, reference).unwrap_or_default();
            let place = start.plus(self.in_freedom(distance));
            self.set_original(TWILIGHT, point, place);
            self.set_current(TWILIGHT, point, place);
        }
        let end = self.original(self.zone1, point).unwrap_or_default();
        let start = self.original(self.zone0, reference).unwrap_or_default();
        let original = self.dual.of(end.minus(start));
        if self.graphics.auto_flip && (original ^ distance) < 0 {
            distance = distance.wrapping_neg();
        }
        if code & 4 != 0 && self.zone0 == self.zone1 {
            let difference = distance.wrapping_sub(original).wrapping_abs();
            if difference > self.graphics.control_value_cut_in {
                distance = original;
            }
        }
        let at = (self.zone1, point);
        self.move_apart(code, at, (self.zone0, reference), distance, original);
    }

    /// `Ins_ALIGNRP`: moves points to the reference point.
    pub(super) fn align_with_reference(&mut self) -> Result<(), Broken> {
        let Some(count) = self.begin_repeat()? else {
            return Ok(());
        };
        let reference = usize::from(self.graphics.rp0);
        if self.has_point(self.zone0, reference) {
            for _ in 0..count {
                let point = usize::from(self.next_argument() as u16);
                let distance = self.current_distance((self.zone1, point), (self.zone0, reference));
                if let Some(distance) = distance {
                    self.move_point(self.zone1, point, distance.wrapping_neg());
                }
            }
        }
        self.graphics.repeat = 1;
        Ok(())
    }

    /// `Ins_IP`: keeps points in proportion to two others that were moved.
    pub(super) fn keep_proportions(&mut self) -> Result<(), Broken> {
        let Some(count) = self.begin_repeat()? else {
            return Ok(());
        };
        self.graphics.repeat = 1;
        let is_twilight = [self.zone0, self.zone1, self.zone2].contains(&TWILIGHT);
        let first = (self.zone0, usize::from(self.graphics.rp1));
        let second = (self.zone1, usize::from(self.graphics.rp2));
        if !self.has_point(first.0, first.1) {
            return Ok(());
        }
        let (mut old_range, mut new_range) = (0, 0);
        if self.has_point(second.0, second.1) {
            old_range = self.proportion(second, first, is_twilight).unwrap_or(0);
            new_range = self.current_distance(second, first).unwrap_or(0);
        }
        for _ in 0..count {
            let point = (self.zone2, self.next_argument() as u32 as usize);
            let Some(old) = self.proportion(point, first, is_twilight) else {
                continue;
            };
            let current = self.current_distance(point, first).unwrap_or(0);
            let distance = if old != 0 && old_range != 0 {
                mul_div(old, new_range, old_range)
            } else {
                old
            };
            self.move_point(point.0, point.1, distance.wrapping_sub(current));
        }
        Ok(())
    }
}
