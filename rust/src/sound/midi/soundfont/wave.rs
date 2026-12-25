//! Reads the waveform of a sample at any speed, with its loop. From FluidSynth 2.6.4
//! (`src/rvoice/fluid_rvoice_dsp.cpp`, `fluid_phase.h`), Copyright (C) 2003 Peter Hanappe and
//! others, LGPL 2.1 or later.

use super::BLOCK;

/// The waveforms of all samples of a soundfont
#[derive(Debug, Default)]
pub struct Waveforms {
    pub values: Vec<i16>,
    /// The lower 8 bits of each value, if there are 24
    pub low_bytes: Option<Vec<u8>>,
}

impl Waveforms {
    /// The value as one of 24 bits
    pub fn value(&self, index: usize) -> i32 {
        let value = self.values.get(index).copied().map_or(0, i32::from) << 8;
        match &self.low_bytes {
            Some(bytes) => value | bytes.get(index).copied().map_or(0, i32::from),
            None => value,
        }
    }
}

/// Which part is played and where it is now. The positions are signed because the generators
/// of a soundfont can set any; [`super::tone`] brings them into the sample before it plays.
#[derive(Clone, Debug, Default)]
pub struct Wave {
    pub start: i32,
    pub end: i32,
    pub loop_start: i32,
    pub loop_end: i32,
    /// The upper 32 bits are the index of a value, the lower ones the way to the next.
    position: u64,
    pub has_looped: bool,
}

/// How the values between those of the sample are found
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interpolation {
    /// From two values
    #[default]
    Linear,
    /// From four values
    Cubic,
}

/// The way from one value to the next has this many steps for the interpolation.
const ROWS: usize = 256;

/// `interp_coeff`: how much of each of the four values
static CUBIC: [[f64; 4]; ROWS] = {
    let mut rows = [[0.0; 4]; ROWS];
    let mut i = 0;
    while i < ROWS {
        let x = i as f64 / ROWS as f64;
        rows[i] = [
            x * (-0.5 + x * (1.0 - 0.5 * x)),
            1.0 + x * x * (1.5 * x - 2.5),
            x * (0.5 + x * (2.0 - 1.5 * x)),
            0.5 * x * x * (x - 1.0),
        ];
        i += 1;
    }
    rows
};

/// `fluid_phase_fract_to_tablerow`
fn row(position: u64) -> usize {
    (position as u32 >> 24) as usize
}

const HALF: u64 = 1 << 31;

/// `fluid_phase_index`
fn index(position: u64) -> u32 {
    (position >> 32) as u32
}

fn at(index: u32) -> u64 {
    u64::from(index) << 32
}

/// `fluid_phase_set_float`, at least the smallest step
fn step(speed: f64) -> u64 {
    let whole = speed as u64;
    let fraction = (speed - whole as f64) * 4_294_967_296.0;
    (whole << 32 | u64::from(fraction as u32)).max(1)
}

/// `compute_interpolation_steps`: how many steps until the position is not before `end` any
/// more, at most `room`
fn steps_to(end: u64, position: u64, step: u64, room: usize) -> usize {
    // It can be a little below 0. Anything more is a position that is too far for its type.
    if position.cast_signed() < -(1 << 32) {
        return 0;
    }
    match u64::try_from(end.wrapping_sub(position).cast_signed()) {
        Ok(distance) => distance.div_ceil(step).min(room as u64) as usize,
        Err(_) => 0,
    }
}

/// The values of the samples as numbers of 24 bits, and 0 where there are none
trait Values {
    fn one(&self, index: u32) -> f64;

    /// The one with the index `first` and those after it
    fn copy(&self, first: u32, to: &mut [f64]) {
        for (index, to) in to.iter_mut().enumerate() {
            *to = self.one(first.wrapping_add(index as u32));
        }
    }
}

/// Most soundfonts have only 16 bits.
struct Values16<'a>(&'a [i16]);

impl Values for Values16<'_> {
    fn one(&self, index: u32) -> f64 {
        let value = self.0.get(index as usize);
        f64::from(value.map_or(0, |&value| i32::from(value) << 8))
    }

    fn copy(&self, first: u32, to: &mut [f64]) {
        let rest = self.0.get(first as usize..);
        if let Some(values) = rest.and_then(|rest| rest.get(..to.len())) {
            for (to, &value) in to.iter_mut().zip(values) {
                *to = f64::from(i32::from(value) << 8);
            }
        } else {
            for (index, to) in to.iter_mut().enumerate() {
                *to = self.one(first.wrapping_add(index as u32));
            }
        }
    }
}

impl Values for Waveforms {
    fn one(&self, index: u32) -> f64 {
        f64::from(self.value(index as usize))
    }
}

/// If a block needs no more values than this, they are converted together, because most of them
/// are needed several times. This is enough for a sound that is played four times as fast.
const WINDOW: usize = 256;

/// Fills a block, one part of the sample after the other.
struct Reader<'a> {
    out: &'a mut [f64; BLOCK],
    count: usize,
    position: u64,
    step: u64,
}

impl Reader<'_> {
    /// How many values can be written for the positions before the index `end`
    fn steps(&self, end: u32) -> usize {
        steps_to(at(end), self.position, self.step, BLOCK - self.count)
    }

    /// Writes the values for the positions before the index `end`, as long as there is room.
    fn read_to(&mut self, end: u32, value: impl Fn(u64) -> f64) {
        let steps = self.steps(end);
        for out in &mut self.out[self.count..][..steps] {
            *out = value(self.position);
            self.position = self.position.wrapping_add(self.step);
        }
        self.count += steps;
    }

    /// Like [`Self::read_to`], where `N` values are needed for each position, the first of them
    /// `before` the position. It does most of the work.
    fn read_middle_to<const N: usize>(
        &mut self,
        end: u32,
        values: &impl Values,
        before: u32,
        between: impl Fn(u64, [f64; N]) -> f64,
    ) {
        let steps = self.steps(end);
        let start = index(self.position);
        let last = self
            .position
            .wrapping_add(self.step.wrapping_mul(steps as u64));
        let way = index(last).wrapping_sub(start) as usize;
        if steps > 1 && way <= WINDOW - N {
            let mut window = [0.0; WINDOW + 4];
            values.copy(start.wrapping_sub(before), &mut window[..way + N]);
            for out in &mut self.out[self.count..][..steps] {
                let first = index(self.position).wrapping_sub(start) as usize % WINDOW;
                *out = between(self.position, std::array::from_fn(|i| window[first + i]));
                self.position = self.position.wrapping_add(self.step);
            }
            self.count += steps;
        } else {
            self.read_to(end, |now| {
                let mut some = [0.0; N];
                values.copy(index(now).wrapping_sub(before), &mut some);
                between(now, some)
            });
        }
    }
}

impl Wave {
    pub fn go_to(&mut self, index: i32) {
        self.position = at(index.cast_unsigned());
    }

    pub fn index(&self) -> i32 {
        index(self.position).cast_signed()
    }

    /// `fluid_rvoice_dsp_interpolate`: returns how many values it has written, which is less than
    /// all at the end of the sample.
    pub fn read(
        &mut self,
        waveforms: &Waveforms,
        speed: f64,
        is_looping: bool,
        interpolation: Interpolation,
        block: &mut [f64; BLOCK],
    ) -> usize {
        let step = step(speed);
        let short = &Values16(&waveforms.values);
        match (interpolation, &waveforms.low_bytes) {
            (Interpolation::Linear, None) => self.read_linear(step, is_looping, block, short),
            (Interpolation::Linear, Some(_)) => {
                self.read_linear(step, is_looping, block, waveforms)
            }
            (Interpolation::Cubic, None) => self.read_cubic(step, is_looping, block, short),
            (Interpolation::Cubic, Some(_)) => self.read_cubic(step, is_looping, block, waveforms),
        }
    }

    /// `fluid_rvoice_dsp_interpolate_linear`
    fn read_linear(
        &mut self,
        step: u64,
        is_looping: bool,
        block: &mut [f64; BLOCK],
        values: &impl Values,
    ) -> usize {
        let between = |position: u64, [first, second]: [f64; 2]| {
            let part = row(position) as f64 / ROWS as f64;
            (1.0 - part) * first + part * second
        };
        let (end, next) = self.end_of_values(is_looping);
        let next = values.one(next);
        let mut reader = Reader {
            out: block,
            count: 0,
            position: self.position,
            step,
        };
        loop {
            reader.read_middle_to(end.wrapping_sub(1), values, 0, between);
            reader.read_to(end, |now| between(now, [values.one(index(now)), next]));
            if self.is_done(&mut reader, end, is_looping) {
                return reader.count;
            }
        }
    }

    /// `fluid_rvoice_dsp_interpolate_4th_order`
    fn read_cubic(
        &mut self,
        step: u64,
        is_looping: bool,
        block: &mut [f64; BLOCK],
        values: &impl Values,
    ) -> usize {
        let between = |position: u64, points: [f64; 4]| {
            let [a, b, c, d] = CUBIC[row(position)];
            a * points[0] + b * points[1] + c * points[2] + d * points[3]
        };
        let (end, next) = self.end_of_values(is_looping);
        let after = if is_looping {
            next.wrapping_add(1)
        } else {
            next
        };
        let (next, after) = (values.one(next), values.one(after));
        let mut reader = Reader {
            out: block,
            count: 0,
            position: self.position,
            step,
        };
        loop {
            // The first value has none before it, or the last one of the loop.
            let (first, before) = if is_looping && self.has_looped {
                (self.loop_start.cast_unsigned(), end.wrapping_sub(1))
            } else {
                (self.start.cast_unsigned(), self.start.cast_unsigned())
            };
            let before = values.one(before);
            let at = |position: u64, offset: i32| {
                values.one(index(position).wrapping_add_signed(offset))
            };
            reader.read_to(first.wrapping_add(1), |now| {
                between(now, [before, at(now, 0), at(now, 1), at(now, 2)])
            });
            reader.read_middle_to(end.wrapping_sub(2), values, 1, between);
            reader.read_to(end.wrapping_sub(1), |now| {
                between(now, [at(now, -1), at(now, 0), at(now, 1), next])
            });
            reader.read_to(end, |now| {
                between(now, [at(now, -1), at(now, 0), next, after])
            });
            if self.is_done(&mut reader, end, is_looping) {
                return reader.count;
            }
        }
    }

    /// The index after the last value, and which one follows the last
    fn end_of_values(&self, is_looping: bool) -> (u32, u32) {
        if is_looping {
            (
                self.loop_end.cast_unsigned(),
                self.loop_start.cast_unsigned(),
            )
        } else {
            (
                self.end.wrapping_add(1).cast_unsigned(),
                self.end.cast_unsigned(),
            )
        }
    }

    /// After all values up to `end`: goes back to the start of the loop, or stops if the block is
    /// full or nothing follows.
    fn is_done(&mut self, reader: &mut Reader, end: u32, is_looping: bool) -> bool {
        if is_looping && index(reader.position) >= end {
            reader.position = self.back_into_loop(reader.position, index(reader.position));
        }
        let is_done = !is_looping || reader.count == BLOCK;
        if is_done {
            self.position = reader.position;
        }
        is_done
    }

    /// `fluid_rvoice_dsp_silence`: like [`Self::read`] for a voice that cannot be heard now.
    /// It counts with the nearest index.
    pub fn skip(&mut self, speed: f64, is_looping: bool) -> usize {
        let step = step(speed);
        let mut position = self.position;
        let end = if is_looping {
            self.loop_end
        } else {
            self.end.wrapping_add(1)
        };
        let end = end.cast_unsigned();
        let mut has_looped = false;
        let mut count = 0;
        loop {
            let steps = steps_to(at(end).wrapping_sub(HALF), position, step, BLOCK - count);
            position = position.wrapping_add(step.wrapping_mul(steps as u64));
            count += steps;
            if !is_looping {
                break;
            }
            let nearest = index(position.wrapping_add(HALF));
            if nearest >= end {
                position = self.back_into_loop(position, nearest);
                has_looped = true;
            }
            if count == BLOCK {
                break;
            }
        }
        // `fluid_normalize_loop_phase`: the nearest index was in the loop, this may not be.
        if has_looped && position.cast_signed() < at(self.loop_start.cast_unsigned()).cast_signed()
        {
            position = position.wrapping_add(at(self.loop_length()));
        }
        self.position = position;
        count
    }

    fn loop_length(&self) -> u32 {
        self.loop_end
            .wrapping_sub(self.loop_start)
            .cast_unsigned()
            .max(1)
    }

    /// `fluid_wrap_phase`
    fn back_into_loop(&mut self, position: u64, index: u32) -> u64 {
        self.has_looped = true;
        let too_far = index.wrapping_sub(self.loop_start.cast_unsigned());
        let length = self.loop_length();
        position.wrapping_sub(at(too_far / length * length))
    }
}

#[cfg(test)]
mod tests {
    use super::Interpolation::{Cubic, Linear};
    use super::*;

    fn ramp() -> Waveforms {
        Waveforms {
            values: (0..100).collect(),
            low_bytes: None,
        }
    }

    fn wave() -> Wave {
        Wave {
            end: 99,
            loop_start: 10,
            loop_end: 20,
            ..Wave::default()
        }
    }

    #[test]
    fn stops_after_the_last_value() {
        let (mut wave, mut block) = (wave(), [0.0; BLOCK]);
        assert_eq!(wave.read(&ramp(), 1.5, false, Linear, &mut block), 64);
        assert_eq!(block[..3], [0.0, 1.5 * 256.0, 3.0 * 256.0]);
        assert_eq!(wave.read(&ramp(), 1.5, false, Linear, &mut block), 3);
        // Nothing comes after the last value, so it stays.
        assert_eq!(block[..3], [96.0 * 256.0, 97.5 * 256.0, 99.0 * 256.0]);
        assert!(!wave.has_looped);
    }

    #[test]
    fn goes_back_to_the_start_of_the_loop() {
        let (mut wave, mut block) = (wave(), [0.0; BLOCK]);
        wave.go_to(18);
        assert_eq!(wave.read(&ramp(), 0.5, true, Linear, &mut block), 64);
        let start: Vec<f64> = block[..6].iter().map(|value| value / 256.0).collect();
        // Between the last value (19) and the first (10)
        assert_eq!(start, [18.0, 18.5, 19.0, 14.5, 10.0, 10.5]);
        assert!(wave.has_looped);
    }

    #[test]
    fn four_values_make_a_curve() {
        let mut values = vec![0; 20];
        values[2] = 100;
        let waveforms = Waveforms {
            values,
            low_bytes: None,
        };
        let (mut wave, mut block) = (wave(), [0.0; BLOCK]);
        wave.end = 6;
        assert_eq!(wave.read(&waveforms, 0.5, false, Cubic, &mut block), 14);
        let start: Vec<f64> = block[..9].iter().map(|value| value / 256.0).collect();
        assert_eq!(
            start,
            [0.0, -6.25, 0.0, 56.25, 100.0, 56.25, 0.0, -6.25, 0.0]
        );
    }

    #[test]
    fn silence_moves_like_sound() {
        for speed in [0.3, 1.0, 7.7, 25.0] {
            let (mut heard, mut skipped) = (wave(), wave());
            for _ in 0..5 {
                heard.read(&ramp(), speed, true, Linear, &mut [0.0; BLOCK]);
                skipped.skip(speed, true);
            }
            assert_eq!(heard.position, skipped.position, "speed {speed}");
        }
    }

    #[test]
    fn any_speed_and_position_is_harmless() {
        for speed in [0.0, 1e-12, 1e9, 2_147_483_520.0] {
            for start in [0, 50, 99, i32::MAX, -1] {
                for is_looping in [false, true] {
                    let mut wave = wave();
                    wave.go_to(start);
                    for _ in 0..4 {
                        for how in [Linear, Cubic] {
                            wave.read(&ramp(), speed, is_looping, how, &mut [0.0; BLOCK]);
                        }
                        wave.skip(speed, is_looping);
                    }
                }
            }
        }
    }

    #[test]
    fn values_of_24_bits() {
        let waveforms = Waveforms {
            values: vec![-1, 1],
            low_bytes: Some(vec![0xFE, 3]),
        };
        assert_eq!([0, 1, 2].map(|i| waveforms.value(i)), [-2, 0x103, 0]);
    }
}
