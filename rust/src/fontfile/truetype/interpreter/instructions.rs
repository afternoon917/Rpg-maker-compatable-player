//! Which code stands for which instruction, and those that only calculate or change the
//! graphics state

use super::super::math::{self, normalize};
use super::state::{Rounding, SuperRounding};
use super::{Broken, GLYPH, Interpreter, MAX_CALLS, Owner, TWILIGHT, VERSION};

impl Interpreter<'_> {
    /// `depth` is how many numbers the stack had before.
    pub(super) fn execute(&mut self, code: u8, depth: usize) -> Result<(), Broken> {
        match code {
            0x00..=0x05 => self.set_axis(code),
            0x06 | 0x07 => {
                if let Some(line) = self.line(code) {
                    self.set_projection(normalize(line.x, line.y));
                }
            }
            0x08 | 0x09 => {
                if let Some(line) = self.line(code) {
                    self.set_freedom(normalize(line.x, line.y));
                }
            }
            0x0a => {
                let direction = self.direction_argument();
                self.set_projection(direction);
            }
            0x0b => {
                let direction = self.direction_argument();
                self.set_freedom(direction);
            }
            0x0c | 0x0d => {
                let direction = if code == 0x0c {
                    self.graphics.projection
                } else {
                    self.graphics.freedom
                };
                self.put(0, direction.x.into());
                self.put(1, direction.y.into());
            }
            0x0e => self.set_freedom(Some(self.graphics.projection)),
            0x0f => self.move_to_crossing(),
            0x10 => self.graphics.rp0 = self.argument(0) as u16,
            0x11 => self.graphics.rp1 = self.argument(0) as u16,
            0x12 => self.graphics.rp2 = self.argument(0) as u16,
            0x13..=0x16 => self.choose_zones(code),
            0x17 => match self.argument(0) {
                ..0 => return Err(Broken),
                repeat => self.graphics.repeat = repeat.min(0xffff),
            },
            0x18 => self.rounding = Rounding::ToGrid,
            0x19 => self.rounding = Rounding::ToHalfGrid,
            0x1a => self.graphics.minimum_distance = self.argument(0),
            0x1b => return self.skip_else(),
            0x1c => return self.jump(),
            0x1d => self.graphics.control_value_cut_in = self.argument(0),
            0x1e => self.graphics.single_width_cut_in = self.argument(0),
            0x1f => {
                let value = math::mul_fix(self.argument(0), self.task.scaling.scale);
                self.graphics.single_width_value = value;
            }

            // DUP, POP, CLEAR, SWAP, DEPTH
            0x20 => self.put(1, self.argument(0)),
            0x21 => {}
            0x22 => self.top = 0,
            0x23 => {
                let (first, second) = (self.argument(0), self.argument(1));
                self.put(0, second);
                self.put(1, first);
            }
            0x24 => self.put(0, depth as i64),
            0x25 | 0x26 => return self.take_from_below(code),
            0x27 => self.align_two(),
            0x29 => self.untouch(),
            0x2a => {
                let times = self.argument(0);
                self.call(self.argument(1), times)?;
                return self.count_repeats(times);
            }
            0x2b => return self.call(self.argument(0), 1),
            0x2c => return self.define_function(),
            0x2d => return self.end_function(),
            0x2e | 0x2f => self.round_point(code),
            0x30 | 0x31 => return self.move_untouched(code == 0x31),
            0x32 | 0x33 => return self.shift_points(code),
            0x34 | 0x35 => return self.shift_contour(code),
            0x36 | 0x37 => return self.shift_zone(code),
            0x38 => return self.shift_by_pixels(),
            0x39 => return self.keep_proportions(),
            0x3a | 0x3b => self.move_to_distance(code),
            0x3c => return self.align_with_reference(),
            0x3d => self.rounding = Rounding::ToDoubleGrid,
            0x3e | 0x3f => self.move_to_control_value(code),

            0x40 | 0x41 => return self.push_counted(code == 0x41),
            // WS, RS
            0x42 => {
                let value = self.argument(1);
                let place = self.storage.get_mut(self.argument(0), self.task.owner);
                if let Some(place) = place {
                    *place = value;
                }
            }
            0x43 => self.put(0, self.storage.get(self.argument(0)).unwrap_or(0)),
            // WCVTP, RCVT
            0x44 => {
                let value = self.for_control_values(self.argument(1));
                self.set_control_value(self.argument(0), |_| value);
            }
            0x45 => self.put(0, self.control_value(self.argument(0)).unwrap_or(0)),
            0x46 | 0x47 => self.read_coordinate(code),
            0x48 => self.set_coordinate(),
            0x49 | 0x4a => self.measure(code),
            0x4b => self.put(0, self.ppem()),
            0x4c => self.put(0, self.task.scaling.point_size),
            0x4d => self.graphics.auto_flip = true,
            0x4e => self.graphics.auto_flip = false,
            // DEBUG
            0x4f => return Err(Broken),

            0x50 => self.join(|a, b| (a < b).into()),
            0x51 => self.join(|a, b| (a <= b).into()),
            0x52 => self.join(|a, b| (a > b).into()),
            0x53 => self.join(|a, b| (a >= b).into()),
            0x54 => self.join(|a, b| (a == b).into()),
            0x55 => self.join(|a, b| (a != b).into()),
            0x56 | 0x57 => {
                let is_odd = self.rounding.round(self.argument(0)) & 64 != 0;
                self.put(0, (is_odd == (code == 0x56)).into());
            }
            0x58 => return self.skip_unless(),
            0x59 => {}
            0x5a => self.join(|a, b| (a != 0 && b != 0).into()),
            0x5b => self.join(|a, b| (a != 0 || b != 0).into()),
            0x5c => self.change(|a| (a == 0).into()),
            0x5d => return self.move_for_size(0),
            0x5e => self.graphics.delta_base = self.argument(0) as u16,
            0x5f => match self.argument(0) {
                shift @ 0..=6 => self.graphics.delta_shift = shift as u16,
                _ => return Err(Broken),
            },

            0x60 => self.join(i64::wrapping_add),
            0x61 => self.join(i64::wrapping_sub),
            0x62 => {
                if self.argument(1) == 0 {
                    return Err(Broken);
                }
                self.join(|a, b| math::mul_div_cut(a, 64, b));
            }
            0x63 => self.join(|a, b| math::mul_div(a, b, 64)),
            0x64 => self.change(i64::wrapping_abs),
            0x65 => self.change(i64::wrapping_neg),
            0x66 => self.change(math::floor),
            0x67 => self.change(math::ceil),
            0x68..=0x6b => {
                let rounding = self.rounding;
                self.change(|value| rounding.round(value));
            }
            // NROUND: only changes the number in other versions
            0x6c..=0x6f => {}

            // WCVTF
            0x70 => {
                let value = math::mul_fix(self.argument(1), self.task.scaling.scale);
                self.set_control_value(self.argument(0), |_| value);
            }
            0x71 => return self.move_for_size(16),
            0x72 => return self.move_for_size(32),
            0x73..=0x75 => return self.change_for_size(i64::from(code - 0x73) * 16),
            0x76 => {
                let rounding = SuperRounding::new(0x4000, self.argument(0));
                self.rounding = Rounding::Super(rounding);
            }
            0x77 => {
                let rounding = SuperRounding::new(0x2d41, self.argument(0));
                self.rounding = Rounding::Super45(rounding);
            }
            0x78 => {
                if self.argument(1) != 0 {
                    return self.jump();
                }
            }
            0x79 => {
                if self.argument(1) == 0 {
                    return self.jump();
                }
            }
            0x7a => self.rounding = Rounding::Off,
            0x7c => self.rounding = Rounding::Up,
            0x7d => self.rounding = Rounding::Down,
            // SANGW, AA: not used any more
            0x7e | 0x7f => {}

            0x80 => return self.flip_points(),
            0x81 | 0x82 => return self.flip_range(code == 0x81),
            0x85 => self.control_drop_outs(),
            0x86 | 0x87 => self.set_directions_to_line(code),
            0x88 => {
                let question = self.argument(0);
                let mut answer = 0;
                if question & 1 != 0 {
                    answer = VERSION;
                }
                if question & 8 != 0 && self.task.axes.is_some() {
                    answer |= 1 << 10;
                }
                self.put(0, answer);
            }
            0x89 => return self.define_instruction(),
            // ROLL
            0x8a => {
                let [a, b, c] = [0, 1, 2].map(|index| self.argument(index));
                self.put(0, b);
                self.put(1, c);
                self.put(2, a);
            }
            0x8b => self.join(i64::max),
            0x8c => self.join(i64::min),
            0x8d => {
                let scan_type = self.argument(0);
                if scan_type >= 0 {
                    self.graphics.scan_type = (scan_type & 0xffff) as i32;
                }
            }
            0x8e => self.control_instructions(),
            0x91 if self.task.axes.is_some() => return self.push_axes(),
            0x92 if self.task.axes.is_some() => self.put(0, 17),
            0xb0..=0xb7 => return self.push(code & 7, false),
            0xb8..=0xbf => return self.push(code & 7, true),
            0xc0..=0xdf => self.move_relative(code),
            0xe0..=0xff => self.move_relative_to_control_value(code),
            _ => return self.call_instruction(code),
        }
        Ok(())
    }

    /// `Ins_SPVFS`, `Ins_SFVFS`. No change if both are 0.
    fn direction_argument(&self) -> Option<math::Direction> {
        let part = |index| i64::from(self.argument(index) as i16);
        normalize(part(0), part(1))
    }

    /// `Ins_SxyTCA`
    fn set_axis(&mut self, code: u8) {
        let x = i16::from(code & 1) << 14;
        let axis = math::Direction { x, y: x ^ 0x4000 };
        if code < 4 {
            self.graphics.projection = axis;
            self.graphics.dual = axis;
        }
        if code & 2 == 0 {
            self.graphics.freedom = axis;
        }
        self.update_directions();
    }

    /// `Ins_SZP0`, `Ins_SZP1`, `Ins_SZP2`, `Ins_SZPS`
    fn choose_zones(&mut self, code: u8) {
        let zone = match self.argument(0) as i32 {
            0 => TWILIGHT,
            1 => GLYPH,
            _ => return,
        };
        if matches!(code, 0x13 | 0x16) {
            self.zone0 = zone;
        }
        if matches!(code, 0x14 | 0x16) {
            self.zone1 = zone;
        }
        if matches!(code, 0x15 | 0x16) {
            self.zone2 = zone;
        }
    }

    /// `Ins_CINDEX`, `Ins_MINDEX`: copies or moves a number up from deeper in the stack
    fn take_from_below(&mut self, code: u8) -> Result<(), Broken> {
        let distance = usize::try_from(self.argument(0)).unwrap_or(0);
        let place = self.arguments.checked_sub(distance);
        let place = place.filter(|_| distance > 0);
        if code == 0x25 {
            let value = place.and_then(|place| self.stack.get(place)).copied();
            self.put(0, value.unwrap_or(0));
        } else if let Some(place) = place {
            self.work.take(distance / 16)?;
            let numbers = self.stack.get_mut(place..self.arguments);
            numbers.ok_or(Broken)?.rotate_left(1);
        }
        Ok(())
    }

    /// `Ins_PUSHB`, `Ins_PUSHW`
    fn push(&mut self, more: u8, are_words: bool) -> Result<(), Broken> {
        self.push_from(self.position + 1, usize::from(more) + 1, are_words)
    }

    /// `Ins_NPUSHB`, `Ins_NPUSHW`
    fn push_counted(&mut self, are_words: bool) -> Result<(), Broken> {
        let count = self.code.get(self.position + 1).copied().ok_or(Broken)?;
        self.top += usize::from(count);
        self.push_from(self.position + 2, usize::from(count), are_words)
    }

    fn push_from(&mut self, start: usize, count: usize, are_words: bool) -> Result<(), Broken> {
        let end = start + count * if are_words { 2 } else { 1 };
        let bytes = self.code.get(start..end).ok_or(Broken)?;
        let places = self.arguments..self.arguments + count;
        let places = self.stack.get_mut(places).ok_or(Broken)?;
        if are_words {
            for (place, word) in places.iter_mut().zip(bytes.chunks_exact(2)) {
                *place = i16::from_be_bytes([word[0], word[1]]).into();
            }
        } else {
            for (place, byte) in places.iter_mut().zip(bytes) {
                *place = (*byte).into();
            }
        }
        self.length = end - self.position;
        Ok(())
    }

    /// `Ins_GETVARIATION`: the place of the default instance is 0 on all axes
    fn push_axes(&mut self) -> Result<(), Broken> {
        let count = usize::from(self.task.axes.unwrap_or(0));
        let places = self.arguments..self.arguments + count;
        self.stack.get_mut(places).ok_or(Broken)?.fill(0);
        self.top += count;
        Ok(())
    }

    /// `Ins_SCANCTRL`: if thin lines are kept at this size. The glyph is never rotated or
    /// stretched for FreeType.
    fn control_drop_outs(&mut self) {
        let argument = self.argument(0);
        let size = argument & 0xff;
        let ppem = i64::from(self.task.scaling.ppem);
        match size {
            0xff => self.graphics.scan_control = true,
            0 => self.graphics.scan_control = false,
            _ => {
                if argument & 0x100 != 0 && ppem <= size {
                    self.graphics.scan_control = true;
                }
                if argument & 0x800 != 0 && ppem > size {
                    self.graphics.scan_control = false;
                }
            }
        }
    }

    /// `Ins_INSTCTRL`: `prep` can switch off the hints. A glyph can ask for the rules that keep old
    /// fonts from breaking with ClearType, also in black and white.
    fn control_instructions(&mut self) {
        let (value, switch) = (self.argument(0), self.argument(1));
        if !(1..=3).contains(&switch) {
            return;
        }
        let bit = 1 << (switch - 1);
        if value != 0 && value != bit {
            return;
        }
        match self.task.owner {
            Owner::Size => {
                self.graphics.instruct_control &= !(bit as u8);
                self.graphics.instruct_control |= value as u8;
            }
            Owner::Glyph if switch == 3 => self.compatibility = value as u8 ^ 4,
            _ => {}
        }
    }

    pub(super) fn check_calls(&self) -> Result<(), Broken> {
        if self.calls.len() < MAX_CALLS {
            Ok(())
        } else {
            Err(Broken)
        }
    }
}
