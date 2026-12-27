//! `src/mix_all.c`: adds a run of one voice to the sum, with cubic spline interpolation. Only
//! the functions for two channels of output are needed.

use super::format::{GUARD, Pcm};
use super::mixer::Filter;
use super::tables::SPLINE;

/// One call of a mixer function
pub struct Run {
    /// Where in the sample, in frames
    pub pos: f64,
    /// Frames for each frame of output, with 16 bits after the point
    pub step: i32,
    /// The last so many frames have the new volume; those before go there step by step
    pub ramp: usize,
    pub volume: [i32; 2],
    pub old: [i32; 2],
    pub delta: [i32; 2],
}

/// The values of a sample as 16 bit numbers
trait Value: Copy {
    /// How far the sum of the spline is shifted down
    const SHIFT: u32;
    fn get(self) -> i32;
}

impl Value for i8 {
    const SHIFT: u32 = 6;
    fn get(self) -> i32 {
        i32::from(self)
    }
}

impl Value for i16 {
    const SHIFT: u32 = 14;
    fn get(self) -> i32 {
        i32::from(self)
    }
}

pub fn paint(
    data: &Pcm,
    wide: bool,
    stereo: bool,
    run: &Run,
    filtered: bool,
    filter: &mut Filter,
    out: &mut [i32],
) {
    match data {
        Pcm::Narrow(data) if !wide => with_channels(data, stereo, run, filtered, filter, out),
        Pcm::Wide(data) if wide => with_channels(data, stereo, run, filtered, filter, out),
        _ => {}
    }
}

fn with_channels<T: Value>(
    data: &[T],
    stereo: bool,
    run: &Run,
    filtered: bool,
    filter: &mut Filter,
    out: &mut [i32],
) {
    match (stereo, filtered) {
        (false, false) => voice::<T, 1, false>(data, run, filter, out),
        (false, true) => voice::<T, 1, true>(data, run, filter, out),
        (true, false) => voice::<T, 2, false>(data, run, filter, out),
        (true, true) => voice::<T, 2, true>(data, run, filter, out),
    }
}

/// `SPLINE_16BIT` and `SPLINE_8BIT`
#[inline(always)]
fn spline<T: Value, const CHANNELS: usize>(data: &[T], at: i64, frac: i32) -> i32 {
    let weights = &SPLINE[((frac >> 6) & 1023) as usize];
    // The four frames around the position. One check for all of them: this is the hottest
    // place of the player.
    let at = usize::try_from(at).unwrap_or(usize::MAX);
    let [v0, v1, v2, v3] = match data.get(at..).and_then(|d| d.get(..3 * CHANNELS + 1)) {
        Some(d) => [0, 1, 2, 3].map(|i| d[i * CHANNELS].get()),
        // Behind the ends of the sample there is silence
        None => [0, 1, 2, 3].map(|i| {
            let index = at.saturating_add(i * CHANNELS);
            data.get(index).map_or(0, |v| v.get())
        }),
    };
    let sum = i32::from(weights[0])
        .wrapping_mul(v0)
        .wrapping_add(i32::from(weights[1]).wrapping_mul(v1))
        .wrapping_add(i32::from(weights[3]).wrapping_mul(v3))
        .wrapping_add(i32::from(weights[2]).wrapping_mul(v2));
    sum >> T::SHIFT
}

/// `FILTER_LEFT`
#[inline(always)]
fn resonate(value: i32, [a0, b0, b1]: [i64; 3], memory: &mut [i32; 2]) -> i32 {
    let input = i64::from((value as u32).wrapping_shl(15) as i32);
    let sum = a0
        .wrapping_mul(input)
        .wrapping_add(b0.wrapping_mul(i64::from(memory[0])))
        .wrapping_add(b1.wrapping_mul(i64::from(memory[1])))
        >> 22;
    let clamped = sum.clamp(-65536 * (1 << 15), 65535 * (1 << 15)) as i32;
    memory[1] = memory[0];
    memory[0] = clamped;
    clamped >> 15
}

/// Where a mixer function is in its sample, and the memory of its filter
struct Cursor<'a, T> {
    data: &'a [T],
    /// The index of the frame before the current one, in `data`
    at: i64,
    frac: i32,
    step: i32,
    coefficients: [i64; 3],
    left: [i32; 2],
    right: [i32; 2],
}

impl<T: Value> Cursor<'_, T> {
    /// The values of the next frame of output, before the volume
    #[inline(always)]
    fn next<const CHANNELS: usize, const FILTERED: bool>(&mut self) -> [i32; 2] {
        let mut l = spline::<T, CHANNELS>(self.data, self.at, self.frac);
        let mut r = if CHANNELS == 2 {
            spline::<T, CHANNELS>(self.data, self.at + 1, self.frac)
        } else {
            0
        };
        if FILTERED {
            l = resonate(l, self.coefficients, &mut self.left);
            if CHANNELS == 2 {
                r = resonate(r, self.coefficients, &mut self.right);
            }
        }
        if CHANNELS == 1 {
            r = l;
        }
        self.frac = self.frac.wrapping_add(self.step);
        self.at += i64::from(self.frac >> 16) * CHANNELS as i64;
        self.frac &= 0xffff;
        [l, r]
    }
}

#[inline(always)]
fn add(frame: &mut [i32; 2], values: [i32; 2], levels: [i32; 2]) {
    for i in 0..2 {
        frame[i] = frame[i].wrapping_add(values[i].wrapping_mul(levels[i]));
    }
}

fn voice<T: Value, const CHANNELS: usize, const FILTERED: bool>(
    data: &[T],
    run: &Run,
    filter: &mut Filter,
    out: &mut [i32],
) {
    let mut cursor = Cursor {
        data,
        at: i64::from(run.pos as i32) * CHANNELS as i64 + GUARD as i64 - CHANNELS as i64,
        frac: (f64::from(1 << 16) * (run.pos - f64::from(run.pos as i32))) as i32,
        step: run.step,
        coefficients: [
            i64::from(filter.a0),
            i64::from(filter.b0),
            i64::from(filter.b1),
        ],
        left: [filter.l1, filter.l2],
        right: [filter.r1, filter.r2],
    };
    let mut old = run.old;
    let (frames, _) = out.as_chunks_mut::<2>();
    let ramping = frames.len().saturating_sub(run.ramp);

    let (first, rest) = frames.split_at_mut(ramping);
    for frame in first {
        let levels = [old[0] >> 8, old[1] >> 8];
        add(frame, cursor.next::<CHANNELS, FILTERED>(), levels);
        old[0] = old[0].wrapping_add(run.delta[0]);
        old[1] = old[1].wrapping_add(run.delta[1]);
    }
    for frame in rest {
        add(frame, cursor.next::<CHANNELS, FILTERED>(), run.volume);
    }

    if FILTERED {
        [filter.l1, filter.l2] = cursor.left;
        [filter.r1, filter.r2] = if CHANNELS == 2 {
            cursor.right
        } else {
            cursor.left
        };
    }
}
