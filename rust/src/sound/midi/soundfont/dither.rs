//! The noise that hides the rounding to 16 bits. From FluidSynth 2.6.4
//! (`src/synth/fluid_synth.c`, `init_dither` and `roundi`), Copyright (C) 2003 Peter Hanappe
//! and others, LGPL 2.1 or later.

use std::sync::LazyLock;

use super::random::Random;

/// Frames after that the noise starts again (`DITHER_SIZE`)
const LENGTH: usize = 48000;

static NOISE: LazyLock<Vec<[f32; 2]>> = LazyLock::new(noise);

fn noise() -> Vec<[f32; 2]> {
    let mut random = Random::new();
    let mut noise = vec![[0.0; 2]; LENGTH];
    for side in 0..2 {
        let mut last = 0.0;
        for frame in &mut noise[..LENGTH - 1] {
            let value = random.next() as f32 / 2_147_483_648.0 - 0.5;
            frame[side] = value - last;
            last = value;
        }
        noise[LENGTH - 1][side] = 0.0 - last;
    }
    noise
}

/// Writes frames as numbers of 16 bits.
pub struct Dither {
    noise: &'static [[f32; 2]],
    index: usize,
}

impl Dither {
    /// `start`: how many frames an earlier synthesizer has already written
    pub fn new(start: usize) -> Self {
        Self {
            noise: &NOISE,
            index: start % LENGTH,
        }
    }

    /// `fluid_synth_write_s16_channels`: the values are from -1 to 1, `out` has both sides
    /// next to each other.
    pub fn write(&mut self, [left, right]: [&[f64]; 2], out: &mut [i16]) {
        for ((out, &left), &right) in out.as_chunks_mut().0.iter_mut().zip(left).zip(right) {
            let noise = self.noise[self.index];
            *out = [
                round(left as f32 * 32766.0 + noise[0]),
                round(right as f32 * 32766.0 + noise[1]),
            ];
            self.index += 1;
            if self.index == self.noise.len() {
                self.index = 0;
            }
        }
    }
}

/// `round_clip_to_i16`: away from zero in the middle between two numbers
fn round(value: f32) -> i16 {
    value.round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_that_of_the_library() {
        let noise = noise();
        // Values of the program on Linux
        assert_eq!(noise[0][0].to_bits(), 0x3EAE_2D16);
        assert_eq!(noise[LENGTH - 1][0].to_bits(), 0xBCF1_63E0);
        assert_eq!(noise[5][1].to_bits(), 0x3F18_11E6);
    }

    #[test]
    fn rounds_and_stays_in_range() {
        let values = [0.499_999_97, 0.5, -0.5, -1.4, 40000.0, -40000.0, f32::NAN];
        assert_eq!(values.map(round), [0, 1, -1, -1, i16::MAX, i16::MIN, 0]);
    }
}
