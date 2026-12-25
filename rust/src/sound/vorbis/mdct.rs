//! From frequencies to a wave.
//!
//! After `mdct.c` and `window.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD licence.
//! The numbers are added in the same order as there, so the last digits are nearly always equal.

use std::f32::consts::FRAC_1_SQRT_2;
use std::f64::consts::PI;

/// `mdct_lookup`: for blocks of one size
pub struct Transform {
    size: usize,
    /// Pairs of cosine and sine: `size / 4` for the butterflies, `size / 4` for the end and
    /// `size / 8` for the sorting
    angles: Vec<[f32; 2]>,
    /// Which pairs of numbers belong together when they are sorted
    order: Vec<[u16; 2]>,
}

impl Transform {
    /// `size` is a power of two from 64 on.
    pub fn new(size: usize) -> Self {
        let turn = |angle: f64, factor: f64| {
            [(angle.cos() * factor) as f32, (angle.sin() * factor) as f32]
        };
        let step = PI / size as f64;
        let butterflies = (0..size / 4).map(|index| turn(-step * (4 * index) as f64, 1.0));
        let end = (0..size / 4).map(|index| turn(step / 2.0 * (2 * index + 1) as f64, 1.0));
        let sorting = (0..size / 8).map(|index| turn(-step * (4 * index + 2) as f64, 0.5));
        let digits = size.ilog2() - 2;
        let order = (0..size as u16 / 8).map(|index| {
            let reversed = index.reverse_bits() >> (16 - digits);
            let last = size as u16 / 4 - 1;
            [last - reversed, reversed]
        });
        Self {
            size,
            angles: butterflies.chain(end).chain(sorting).collect(),
            order: order.collect(),
        }
    }

    /// `mdct_backward`: the first half of `block` are the frequencies.
    pub fn transform(&self, block: &mut [f32]) {
        let (butterflies, rest) = self.angles.split_at(self.size / 4);
        let (end, sorting) = rest.split_at(self.size / 4);
        let (start, wave) = block.split_at_mut(self.size / 2);
        self.rotate(start, wave);
        let (pairs, _) = wave.as_chunks_mut::<2>();
        let mut size = pairs.len();
        let mut stride = 2;
        while size > 16 {
            for part in pairs.chunks_exact_mut(size) {
                butterfly(part, butterflies, stride);
            }
            size /= 2;
            stride *= 2;
        }
        for part in pairs.as_chunks_mut().0 {
            butterfly_16(part);
        }
        self.sort(wave, start, sorting);
        rotate_back(start, wave, end);

        // Both halves of the wave are symmetric.
        let (left, right) = wave.split_at_mut(self.size / 4);
        let (first, second) = start.split_at_mut(self.size / 4);
        first.copy_from_slice(left);
        for (mirrored, value) in second.iter_mut().zip(left.iter().rev()) {
            *mirrored = -value;
        }
        for (mirrored, value) in left.iter_mut().rev().zip(right) {
            *mirrored = *value;
        }
    }

    fn rotate(&self, frequencies: &[f32], wave: &mut [f32]) {
        let quarter = self.size / 8;
        let (left, right) = wave.as_chunks_mut::<2>().0.split_at_mut(quarter);
        let groups = frequencies.as_chunks::<4>().0.iter().rev();
        let angles = self.angles[quarter..].iter();
        for ((pair, group), [cosine, sine]) in left.iter_mut().rev().zip(groups.clone()).zip(angles)
        {
            let [_, first, _, second] = group;
            *pair = [
                -second * sine - first * cosine,
                first * sine - second * cosine,
            ];
        }
        let angles = self.angles[..quarter].iter().rev();
        for ((pair, group), [cosine, sine]) in right.iter_mut().zip(groups).zip(angles) {
            let [first, _, second, _] = group;
            *pair = [
                first * sine + second * cosine,
                first * cosine - second * sine,
            ];
        }
    }

    /// `mdct_bitreverse`
    fn sort(&self, from: &[f32], to: &mut [f32], angles: &[[f32; 2]]) {
        let from = from.as_chunks::<2>().0;
        let (left, right) = to.as_chunks_mut::<2>().0.split_at_mut(self.size / 8);
        let places = left.iter_mut().zip(right.iter_mut().rev());
        for (((left, right), order), [cosine, sine]) in places.zip(&self.order).zip(angles) {
            let [a, b] = order.map(|index| from[usize::from(index)]);
            let (difference, sum) = (a[1] - b[1], a[0] + b[0]);
            let turned = [
                sum * cosine + difference * sine,
                sum * sine - difference * cosine,
            ];
            let half = [(a[1] + b[1]) * 0.5, (a[0] - b[0]) * 0.5];
            *left = [half[0] + turned[0], half[1] + turned[1]];
            *right = [half[0] - turned[0], turned[1] - half[1]];
        }
    }
}

/// The last step of `mdct_backward`
fn rotate_back(from: &[f32], wave: &mut [f32], angles: &[[f32; 2]]) {
    let (left, right) = wave.split_at_mut(wave.len() / 2);
    let places = left.iter_mut().rev().zip(right);
    for (((left, right), pair), [cosine, sine]) in places.zip(from.as_chunks::<2>().0).zip(angles) {
        *left = pair[0] * sine - pair[1] * cosine;
        *right = -(pair[0] * cosine + pair[1] * sine);
    }
}

/// `mdct_butterfly_first` and `mdct_butterfly_generic`
fn butterfly(pairs: &mut [[f32; 2]], angles: &[[f32; 2]], stride: usize) {
    let (low, high) = pairs.split_at_mut(pairs.len() / 2);
    let angles = angles.iter().step_by(stride);
    for ((low, high), [cosine, sine]) in low.iter_mut().rev().zip(high.iter_mut().rev()).zip(angles)
    {
        let (a, b) = (high[0] - low[0], high[1] - low[1]);
        high[0] += low[0];
        high[1] += low[1];
        *low = [b * sine + a * cosine, b * cosine - a * sine];
    }
}

/// Cosine and sine of an eighth of half a circle, and of a quarter
const COSINE: f32 = 0.923_879_5;
const SINE: f32 = 0.382_683_43;
const DIAGONAL: f32 = FRAC_1_SQRT_2;

/// Adds the first half to the second one. Returns what is left at one place of the first one.
#[inline]
fn cross<const N: usize>(x: &mut [[f32; 2]; N], index: usize) -> [f32; 2] {
    let (low, high) = (x[index], x[index + N / 2]);
    x[index + N / 2] = [high[0] + low[0], high[1] + low[1]];
    [high[0] - low[0], high[1] - low[1]]
}

fn butterfly_16(x: &mut [[f32; 2]; 16]) {
    let [a, b] = cross(x, 0);
    x[0] = [-b * SINE - a * COSINE, a * SINE - b * COSINE];
    let [a, b] = cross(x, 1);
    x[1] = [(-a - b) * DIAGONAL, (a - b) * DIAGONAL];
    let [a, b] = cross(x, 2);
    x[2] = [-b * COSINE - a * SINE, a * COSINE - b * SINE];
    let [a, b] = cross(x, 3);
    x[3] = [-b, a];
    let [a, b] = cross(x, 4);
    x[4] = [a * SINE - b * COSINE, b * SINE + a * COSINE];
    let [a, b] = cross(x, 5);
    x[5] = [(a - b) * DIAGONAL, (a + b) * DIAGONAL];
    let [a, b] = cross(x, 6);
    x[6] = [a * COSINE - b * SINE, a * SINE + b * COSINE];
    x[7] = cross(x, 7);
    for half in x.as_chunks_mut().0 {
        butterfly_8(half);
    }
}

fn butterfly_8(x: &mut [[f32; 2]; 8]) {
    let [a, b] = cross(x, 0);
    x[0] = [(-a - b) * DIAGONAL, (a - b) * DIAGONAL];
    let [a, b] = cross(x, 1);
    x[1] = [-b, a];
    let [a, b] = cross(x, 2);
    x[2] = [(a - b) * DIAGONAL, (a + b) * DIAGONAL];
    x[3] = cross(x, 3);
    for half in x.as_chunks_mut().0 {
        butterfly_4(half);
    }
}

fn butterfly_4(x: &mut [[f32; 2]; 4]) {
    let [a, b] = cross(x, 0);
    let [c, d] = cross(x, 1);
    x[0] = [c + b, d - a];
    x[1] = [c - b, d + a];
    let [a, b] = x[2];
    let [c, d] = x[3];
    x[2] = [c - a, d - b];
    x[3] = [c + a, d + b];
}

/// The first half of the window for blocks of a size: `vwin64` to `vwin8192`
pub fn window(size: usize) -> Vec<f32> {
    let half = size / 2;
    let value = |index: usize| {
        let place = (index as f64 + 0.5) / half as f64;
        ((place * PI / 2.0).sin().powi(2) * PI / 2.0).sin() as f32
    };
    (0..half).map(value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The definition in the Vorbis specification
    fn slow_transform(frequencies: &[f32]) -> Vec<f64> {
        let size = frequencies.len() as f64 * 2.0;
        let sample = |time: usize| {
            let values = frequencies.iter().enumerate();
            let values = values.map(|(index, &value)| {
                let time = 2.0 * time as f64 + 1.0 + size / 2.0;
                f64::from(value) * (PI / (2.0 * size) * time * (2 * index + 1) as f64).cos()
            });
            values.sum()
        };
        (0..frequencies.len() * 2).map(sample).collect()
    }

    #[test]
    fn waves_are_equal_to_the_definition() {
        for size in [64, 128, 256, 1024] {
            let value = |index: usize| (index * 7919 % 101) as f32 - 50.0;
            let mut block = vec![f32::NAN; size];
            block[..size / 2]
                .iter_mut()
                .enumerate()
                .for_each(|(index, frequency)| *frequency = value(index));
            let expected = slow_transform(&block[..size / 2]);
            Transform::new(size).transform(&mut block);
            for (value, expected) in block.iter().zip(expected) {
                assert!(
                    (f64::from(*value) - expected).abs() < 0.01,
                    "{value} {expected}"
                );
            }
        }
    }

    #[test]
    fn both_halves_of_the_window_together_are_one() {
        let window = window(256);
        assert_eq!(window.len(), 128);
        for (up, down) in window.iter().zip(window.iter().rev()) {
            assert!((up * up + down * down - 1.0).abs() < 1e-6);
        }
        assert!(window.is_sorted());
    }
}
