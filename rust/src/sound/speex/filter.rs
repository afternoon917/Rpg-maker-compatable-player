//! The filters of the resampler: a windowed sinc, as a table with one filter for each phase or
//! with points to interpolate between. Part of libspeexdsp 1.2.1, see [`super`] for its authors
//! and licence.

use std::f64::consts::PI;

use super::multiply_fraction;

/// Coefficients that a table may have. The original would take up to 2 GB; with the rates and
/// pitches that the game can set, this is never reached.
const MOST_COEFFICIENTS: u64 = 1 << 22;
/// `INT_MAX / sizeof(float)`
const MOST_IN_C: u64 = i32::MAX as u64 / 4;

/// `QualityMapping`
pub struct Quality {
    length: u32,
    oversample: u32,
    downsample_bandwidth: f32,
    upsample_bandwidth: f32,
    window: Window,
}

/// `FuncDef`: a Kaiser window as points of a curve
#[derive(Clone, Copy)]
struct Window {
    table: &'static [f64],
    oversample: u32,
}

const fn quality(
    length: u32,
    oversample: u32,
    downsample_bandwidth: f32,
    upsample_bandwidth: f32,
    window: (&'static [f64], u32),
) -> Quality {
    Quality {
        length,
        oversample,
        downsample_bandwidth,
        upsample_bandwidth,
        window: Window {
            table: window.0,
            oversample: window.1,
        },
    }
}

const SIX: (&[f64], u32) = (&KAISER6, 32);
const EIGHT: (&[f64], u32) = (&KAISER8, 32);
const TEN: (&[f64], u32) = (&KAISER10, 32);
const TWELVE: (&[f64], u32) = (&KAISER12, 64);

/// `quality_map`, from 0 to 10
pub static QUALITIES: [Quality; 11] = [
    quality(8, 4, 0.830, 0.860, SIX),
    quality(16, 4, 0.850, 0.880, SIX),
    quality(32, 4, 0.882, 0.910, SIX),
    quality(48, 8, 0.895, 0.917, EIGHT),
    quality(64, 8, 0.921, 0.940, EIGHT),
    quality(80, 16, 0.922, 0.940, TEN),
    quality(96, 16, 0.940, 0.945, TEN),
    quality(128, 16, 0.950, 0.950, TEN),
    quality(160, 16, 0.960, 0.960, TEN),
    quality(192, 32, 0.968, 0.968, TWELVE),
    quality(256, 32, 0.975, 0.975, TWELVE),
];

/// `resampler_ptr`
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Method {
    /// `resampler_basic_zero`, after a filter that could not be made
    #[default]
    Silent,
    /// One filter for each phase
    Direct,
    /// Points that are a fraction of an input sample apart
    Interpolated,
}

/// The filter for one ratio of rates
#[derive(Default)]
pub struct Filter {
    /// Input samples for each output sample
    pub length: usize,
    method: Method,
    /// The two high qualities sum in `f64`.
    is_precise: bool,
    oversample: u32,
    /// Input samples from one output sample to the next, whole and in parts of the denominator
    advance: i32,
    advance_fraction: u32,
    /// Never gets shorter. After a change of rates that was given up, the old filter is used with
    /// the new rates, and it can read beyond the part that belongs to it.
    table: Vec<f32>,
}

impl Filter {
    pub fn is_missing(&self) -> bool {
        self.method == Method::Silent
    }

    /// The first part of `update_filter`. False if there can be no filter; then the length stays
    /// as it was.
    pub fn update(&mut self, quality: &Quality, numerator: u32, denominator: u32) -> bool {
        self.advance = (numerator / denominator) as i32;
        self.advance_fraction = numerator % denominator;
        self.oversample = quality.oversample;
        self.is_precise = quality.length > QUALITIES[8].length;
        let mut length = quality.length;
        let cutoff = if numerator > denominator {
            // Down-sampling takes a longer filter
            let Some(longer) = multiply_fraction(length, numerator, denominator) else {
                self.method = Method::Silent;
                return false;
            };
            // A multiple of 8
            length = (longer.wrapping_sub(1) & !7).wrapping_add(8);
            for factor in [2, 4, 8, 16] {
                if denominator.wrapping_mul(factor) < numerator {
                    self.oversample >>= 1;
                }
            }
            self.oversample = self.oversample.max(1);
            quality.downsample_bandwidth * denominator as f32 / numerator as f32
        } else {
            quality.upsample_bandwidth
        };

        // The one that needs less memory
        let direct = u64::from(length) * u64::from(denominator);
        let interpolated = u64::from(length) * u64::from(self.oversample) + 8;
        let is_direct = direct <= interpolated && direct <= MOST_IN_C;
        let size = if is_direct { direct } else { interpolated };
        if length == 0 || size > MOST_COEFFICIENTS {
            self.method = Method::Silent;
            return false;
        }
        self.length = length as usize;
        if self.table.len() < size as usize {
            self.table.resize(size as usize, 0.0);
        }
        let sinc = |x| sinc(cutoff, x, length as i32, quality.window);
        if is_direct {
            let filters = self.table.chunks_exact_mut(self.length);
            for (phase, filter) in (0..denominator).zip(filters) {
                let offset = phase as f32 / denominator as f32;
                for (j, coefficient) in filter.iter_mut().enumerate() {
                    let x = j as i32 - length as i32 / 2 + 1;
                    *coefficient = sinc(x as f32 - offset);
                }
            }
            self.method = Method::Direct;
        } else {
            let points = (-4..).zip(&mut self.table[..size as usize]);
            for (i, coefficient) in points {
                let i: i32 = i;
                *coefficient = sinc(i as f32 / self.oversample as f32 - (length / 2) as f32);
            }
            self.method = Method::Interpolated;
        }
        true
    }

    /// The `resampler_basic_*` functions: writes output samples of `memory` as long as their
    /// first input sample is before `input_frames`. Returns how many.
    pub fn run(
        &self,
        memory: &[f32],
        input_frames: usize,
        state: (&mut i32, &mut u32),
        denominator: u32,
        output_frames: usize,
        sink: &mut impl FnMut(usize, f32),
    ) -> usize {
        let length = self.length;
        let phases = |fraction: u32| {
            let start = fraction as usize * length;
            self.table.get(start..start + length)
        };
        let steps = Steps {
            memory,
            input_frames: input_frames as i32,
            length,
            advance: self.advance,
            advance_fraction: self.advance_fraction,
            denominator,
            output_frames,
        };
        match (self.method, self.is_precise) {
            (Method::Silent, _) => steps.run(state, sink, |_, _| 0.0),
            (Method::Direct, false) => steps.run(state, sink, |input, fraction| {
                phases(fraction).map_or(0.0, |filter| sum(filter, input))
            }),
            (Method::Direct, true) => steps.run(state, sink, |input, fraction| {
                phases(fraction).map_or(0.0, |filter| precise_sum(filter, input))
            }),
            (Method::Interpolated, false) => steps.run(state, sink, |input, fraction| {
                let (start, weights) = self.between(fraction, denominator);
                self.interpolate(input, start, weights)
            }),
            (Method::Interpolated, true) => steps.run(state, sink, |input, fraction| {
                let (start, weights) = self.between(fraction, denominator);
                self.precise_interpolate(input, start, weights)
            }),
        }
    }

    /// Where the four points around a phase begin in the table, and their weights
    fn between(&self, fraction: u32, denominator: u32) -> (usize, [f32; 4]) {
        let position = fraction.wrapping_mul(self.oversample);
        let offset = position / denominator;
        let rest = (position % denominator) as f32 / denominator as f32;
        let start = (self.oversample as usize + 2).wrapping_sub(offset as usize);
        (start, cubic_weights(rest))
    }

    /// The four points for each input sample. None if `start` is outside of the table, which only
    /// happens after a change of rates that was given up.
    fn points(&self, start: usize) -> impl Iterator<Item = &[f32; 4]> {
        let step = self.oversample as usize;
        let end = start.wrapping_add((self.length - 1) * step + 4);
        let points = self.table.get(start..end).unwrap_or(&[]);
        points
            .windows(4)
            .step_by(step)
            .filter_map(|points| points.try_into().ok())
    }

    fn interpolate(&self, input: &[f32], start: usize, weights: [f32; 4]) -> f32 {
        let mut sums = [0.0f32; 4];
        for (&sample, points) in input.iter().zip(self.points(start)) {
            for (sum, point) in sums.iter_mut().zip(points) {
                *sum += sample * point;
            }
        }
        weights[0] * sums[0] + weights[1] * sums[1] + weights[2] * sums[2] + weights[3] * sums[3]
    }

    fn precise_interpolate(&self, input: &[f32], start: usize, weights: [f32; 4]) -> f32 {
        let mut sums = [0.0f64; 4];
        for (&sample, points) in input.iter().zip(self.points(start)) {
            for (sum, point) in sums.iter_mut().zip(points) {
                // The product is one of `f32`
                *sum += f64::from(sample * point);
            }
        }
        let weights = weights.map(f64::from);
        let sum = weights[0] * sums[0]
            + weights[1] * sums[1]
            + weights[2] * sums[2]
            + weights[3] * sums[3];
        sum as f32
    }
}

/// How the output samples of one call follow each other
struct Steps<'a> {
    memory: &'a [f32],
    input_frames: i32,
    length: usize,
    advance: i32,
    advance_fraction: u32,
    denominator: u32,
    output_frames: usize,
}

impl Steps<'_> {
    fn run(
        &self,
        (position, fraction): (&mut i32, &mut u32),
        sink: &mut impl FnMut(usize, f32),
        filter: impl Fn(&[f32], u32) -> f32,
    ) -> usize {
        let (mut at, mut part) = (*position, *fraction);
        let mut written = 0;
        while at < self.input_frames && written < self.output_frames {
            // Outside only after numbers that the original cannot work with either
            let start = at as usize;
            let input = self.memory.get(start..start.wrapping_add(self.length));
            sink(written, input.map_or(0.0, |input| filter(input, part)));
            written += 1;
            at = at.wrapping_add(self.advance);
            part = part.wrapping_add(self.advance_fraction);
            if part >= self.denominator {
                part -= self.denominator;
                at = at.wrapping_add(1);
            }
        }
        (*position, *fraction) = (at, part);
        written
    }
}

/// One sum, in the order of the samples
fn sum(filter: &[f32], input: &[f32]) -> f32 {
    let products = filter.iter().zip(input).map(|(a, b)| a * b);
    products.fold(0.0, |sum, product| sum + product)
}

/// Four sums in `f64` of products in `f32`. The length is a multiple of 4.
fn precise_sum(filter: &[f32], input: &[f32]) -> f32 {
    let mut sums = [0.0f64; 4];
    for (filter, input) in filter.chunks_exact(4).zip(input.chunks_exact(4)) {
        for ((sum, a), b) in sums.iter_mut().zip(filter).zip(input) {
            *sum += f64::from(a * b);
        }
    }
    (sums[0] + sums[1] + sums[2] + sums[3]) as f32
}

/// `compute_func`: the window at `x` from 0 to 1, by cubic interpolation
#[allow(clippy::excessive_precision)]
fn window_value(x: f32, window: Window) -> f64 {
    let y = x * window.oversample as f32;
    let index = f64::from(y).floor() as i32;
    let frac = y - index as f32;
    let point = |i: usize| {
        let index = usize::try_from(index).ok().map(|index| index + i);
        index
            .and_then(|index| window.table.get(index))
            .map_or(0.0, |&value| value)
    };
    let cube = f64::from(frac * frac * frac);
    let square = f64::from(frac * frac);
    let frac = f64::from(frac);
    let last = -0.1666666667 * frac + 0.1666666667 * cube;
    let third = frac + 0.5 * square - 0.5 * cube;
    let first = -0.3333333333 * frac + 0.5 * square - 0.1666666667 * cube;
    let second = 1.0 - last - third - first;
    first * point(0) + second * point(1) + third * point(2) + last * point(3)
}

/// `sinc`
fn sinc(cutoff: f32, x: f32, length: i32, window: Window) -> f32 {
    let scaled = x * cutoff;
    let distance = f64::from(x).abs();
    if distance < 1e-6 {
        return cutoff;
    } else if distance > 0.5 * f64::from(length) {
        return 0.0;
    }
    let angle = PI * f64::from(scaled);
    let value = window_value(
        (2.0 * f64::from(x) / f64::from(length)).abs() as f32,
        window,
    );
    (f64::from(cutoff) * angle.sin() / angle * value) as f32
}

/// `cubic_coef`
fn cubic_weights(frac: f32) -> [f32; 4] {
    let first = -0.16667 * frac + 0.16667 * frac * frac * frac;
    let second = frac + 0.5 * frac * frac - 0.5 * frac * frac * frac;
    let last = -0.33333 * frac + 0.5 * frac * frac - 0.16667 * frac * frac * frac;
    // So that rounding does not change the volume
    let third = (1.0 - f64::from(first) - f64::from(second) - f64::from(last)) as f32;
    [first, second, third, last]
}

#[rustfmt::skip]
const KAISER6: [f64; 36] = [
    0.99733006, 1.00000000, 0.99733006, 0.98935595, 0.97618418, 0.95799003,
    0.93501423, 0.90755855, 0.87598009, 0.84068475, 0.80211977, 0.76076565,
    0.71712752, 0.67172623, 0.62508937, 0.57774224, 0.53019925, 0.48295561,
    0.43647969, 0.39120616, 0.34752997, 0.30580127, 0.26632152, 0.22934058,
    0.19505503, 0.16360756, 0.13508755, 0.10953262, 0.08693120, 0.06722600,
    0.05031820, 0.03607231, 0.02432151, 0.01487334, 0.00752000, 0.00000000,
];

#[rustfmt::skip]
const KAISER8: [f64; 36] = [
    0.99635258, 1.00000000, 0.99635258, 0.98548012, 0.96759014, 0.94302200,
    0.91223751, 0.87580811, 0.83439927, 0.78875245, 0.73966538, 0.68797126,
    0.63451750, 0.58014482, 0.52566725, 0.47185369, 0.41941150, 0.36897272,
    0.32108304, 0.27619388, 0.23465776, 0.19672670, 0.16255380, 0.13219758,
    0.10562887, 0.08273982, 0.06335451, 0.04724088, 0.03412321, 0.02369490,
    0.01563093, 0.00959968, 0.00527363, 0.00233883, 0.00050000, 0.00000000,
];

#[rustfmt::skip]
const KAISER10: [f64; 36] = [
    0.99537781, 1.00000000, 0.99537781, 0.98162644, 0.95908712, 0.92831446,
    0.89005583, 0.84522401, 0.79486424, 0.74011713, 0.68217934, 0.62226347,
    0.56155915, 0.50119680, 0.44221549, 0.38553619, 0.33194107, 0.28205962,
    0.23636152, 0.19515633, 0.15859932, 0.12670280, 0.09935205, 0.07632451,
    0.05731132, 0.04193980, 0.02979584, 0.02044510, 0.01345224, 0.00839739,
    0.00488951, 0.00257636, 0.00115101, 0.00035515, 0.00000000, 0.00000000,
];

#[rustfmt::skip]
const KAISER12: [f64; 68] = [
    0.99859849, 1.00000000, 0.99859849, 0.99440475, 0.98745105, 0.97779076,
    0.96549770, 0.95066529, 0.93340547, 0.91384741, 0.89213598, 0.86843014,
    0.84290116, 0.81573067, 0.78710866, 0.75723148, 0.72629970, 0.69451601,
    0.66208321, 0.62920216, 0.59606986, 0.56287762, 0.52980938, 0.49704014,
    0.46473455, 0.43304576, 0.40211431, 0.37206735, 0.34301800, 0.31506490,
    0.28829195, 0.26276832, 0.23854851, 0.21567274, 0.19416736, 0.17404546,
    0.15530766, 0.13794294, 0.12192957, 0.10723616, 0.09382272, 0.08164178,
    0.07063950, 0.06075685, 0.05193064, 0.04409466, 0.03718069, 0.03111947,
    0.02584161, 0.02127838, 0.01736250, 0.01402878, 0.01121463, 0.00886058,
    0.00691064, 0.00531256, 0.00401805, 0.00298291, 0.00216702, 0.00153438,
    0.00105297, 0.00069463, 0.00043489, 0.00025272, 0.00013031, 0.0000527734,
    0.00001000, 0.00000000,
];
