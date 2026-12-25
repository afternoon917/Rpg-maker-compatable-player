//! From decoded frames to stereo samples of 16 bits.
//!
//! After `opusfile.c` of opusfile 0.12 and `opus_pcm_soft_clip` of libopus 1.4, by the Xiph.Org
//! Foundation, Greg Maxwell, Sebastian Gesemann and contributors, BSD licence.

use crate::sound::ogg::loops::round;

/// `OP_STEREO_DOWNMIX`: how loud the channels are on both sides, for 3 to 8 channels
const SIDES: [&[[f32; 2]]; 6] = [
    &[[0.5858, 0.0], [0.4142, 0.4142], [0.0, 0.5858]],
    &[
        [0.4226, 0.0],
        [0.0, 0.4226],
        [0.366, 0.2114],
        [0.2114, 0.336],
    ],
    &[
        [0.651, 0.0],
        [0.46, 0.46],
        [0.0, 0.651],
        [0.5636, 0.3254],
        [0.3254, 0.5636],
    ],
    &[
        [0.529, 0.0],
        [0.3741, 0.3741],
        [0.0, 0.529],
        [0.4582, 0.2645],
        [0.2645, 0.4582],
        [0.3741, 0.3741],
    ],
    &[
        [0.4553, 0.0],
        [0.322, 0.322],
        [0.0, 0.4553],
        [0.3943, 0.2277],
        [0.2277, 0.3943],
        [0.2788, 0.2788],
        [0.322, 0.322],
    ],
    &[
        [0.3886, 0.0],
        [0.2748, 0.2748],
        [0.0, 0.3886],
        [0.3366, 0.1943],
        [0.1943, 0.3366],
        [0.3366, 0.1943],
        [0.1943, 0.3366],
        [0.2748, 0.2748],
    ],
];

/// Frames without a sound after which there is no noise any more
const SHORT_SILENCE: u8 = 16;
/// Frames without a sound after which the last errors are forgotten
const LONG_SILENCE: u8 = 64;

/// Rounds with noise, so that the error is no sound of its own.
#[derive(Default)]
pub struct Output {
    /// How many of `channels` are used, 0 at the start of a link
    channel_count: usize,
    channels: [Channel; 2],
    /// The last random number
    noise: u32,
    /// Frames since the last sound
    silence: u8,
}

#[derive(Default)]
struct Channel {
    /// Strength of the curve that still has to be applied, see [`Channel::limit`]
    curve: f32,
    /// The last errors before and after the filter: `dither_b` and `dither_a`
    errors: [f32; 4],
    filtered: [f32; 4],
}

impl Output {
    /// For the start of a link or for another place in it. The noise only depends on that.
    pub fn restart(&mut self, serial: u32) {
        self.channel_count = 0;
        self.noise = serial;
    }

    /// `op_float2short_stereo_filter`: writes frames of `channels` samples as stereo and uses
    /// `frames` as a place to calculate. There has to be room for all of them.
    pub fn write(&mut self, frames: &mut [f32], channels: usize, samples: &mut [i16]) {
        match channels {
            1 => {
                self.round::<1>(frames, samples);
                let count = frames.len();
                for index in (0..count).rev() {
                    samples[2 * index + 1] = samples[index];
                    samples[2 * index] = samples[index];
                }
            }
            2 => self.round::<2>(frames, samples),
            _ => {
                let count = mix_to_stereo(frames, channels);
                self.round::<2>(&mut frames[..2 * count], samples);
            }
        }
    }

    /// `op_float2short_filter`
    fn round<const N: usize>(&mut self, frames: &mut [f32], samples: &mut [i16]) {
        const GAIN: f32 = 32753.0;
        if self.channel_count != N {
            for channel in &mut self.channels[..N] {
                channel.curve = 0.0;
            }
            self.silence = LONG_SILENCE + 1;
        }
        self.channel_count = N;
        let frames = frames.as_chunks_mut::<N>().0;
        for (index, channel) in self.channels[..N].iter_mut().enumerate() {
            channel.limit(frames, index);
            if self.silence > LONG_SILENCE {
                channel.filtered = [0.0; 4];
            }
        }
        for (frame, samples) in frames.iter().zip(samples.as_chunks_mut::<N>().0) {
            let has_noise = self.silence <= SHORT_SILENCE;
            let channels = self.channels.iter_mut().zip(frame).zip(samples);
            for ((channel, value), sample) in channels {
                let value = value * GAIN - channel.next_error();
                let noise = if has_noise {
                    next_random(&mut self.noise) - next_random(&mut self.noise)
                } else {
                    0.0
                };
                *sample = round(keep_within(value + noise, -32768.0, 32767.0));
                channel.errors[0] = if has_noise {
                    keep_within(f32::from(*sample) - value, -1.5, 1.5)
                } else {
                    0.0
                };
            }
            self.silence = if frame.iter().all(|&value| value == 0.0) {
                (self.silence + 1).min(LONG_SILENCE + 1)
            } else {
                0
            };
        }
    }
}

/// Like `clamp`, but never gives back something that is no number
fn keep_within(value: f32, lowest: f32, highest: f32) -> f32 {
    value.min(highest).max(lowest)
}

/// `op_rand`: a number from 0 to 1
fn next_random(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(96_314_165).wrapping_add(907_633_515);
    *state as f32 * (1.0 / u32::MAX as f32)
}

impl Channel {
    /// The filter for the errors, so that they are where the ear does not hear them well. They
    /// are moved on, the first one has to be set.
    fn next_error(&mut self) -> f32 {
        const BEFORE: [f32; 4] = [2.2374, -0.7339, -0.1251, -0.6033];
        const AFTER: [f32; 4] = [0.9030, 0.0116, -0.5853, -0.2571];
        let mut sum = 0.0;
        for index in 0..4 {
            sum += BEFORE[index] * self.errors[index] - AFTER[index] * self.filtered[index];
        }
        self.errors.copy_within(..3, 1);
        self.filtered.copy_within(..3, 1);
        self.filtered[0] = sum;
        sum
    }

    /// `opus_pcm_soft_clip`: bends the waves that are too loud, each one between two places where
    /// it is 0. `index` is the place of the channel in the frames.
    fn limit<const N: usize>(&mut self, frames: &mut [[f32; N]], index: usize) {
        const LOUDEST: f32 = 2.0;
        let bend = |value: &mut f32, curve: f32| *value += curve * *value * *value;
        for frame in &mut *frames {
            frame[index] = frame[index].clamp(-LOUDEST, LOUDEST);
        }
        // The last part of the frames before was in the middle of a wave.
        for frame in &mut *frames {
            if frame[index] * self.curve >= 0.0 {
                break;
            }
            bend(&mut frame[index], self.curve);
        }
        let Some(first) = frames.first().map(|frame| frame[index]) else {
            return;
        };
        self.curve = 0.0;
        let mut done = 0;
        while let Some(loud) = frames[done..]
            .iter()
            .position(|frame| frame[index].abs() > 1.0)
        {
            let loud = done + loud;
            let value = frames[loud][index];
            let is_other_side = |frame: &[f32; N]| value * frame[index] < 0.0;
            let start = frames[..loud].iter().rposition(is_other_side);
            let start = start.map_or(0, |last| last + 1);
            let end = frames[loud..].iter().position(is_other_side);
            let end = end.map_or(frames.len(), |end| loud + end);
            let (mut peak, mut largest) = (loud, value.abs());
            for (place, frame) in frames.iter().enumerate().take(end).skip(loud) {
                if frame[index].abs() > largest {
                    (peak, largest) = (place, frame[index].abs());
                }
            }
            let begins_before = start == 0 && value * frames[0][index] >= 0.0;

            // The peak gets 1. The rest is for the rounding.
            let curve = (largest - 1.0) / (largest * largest);
            let curve = curve + curve * 2.4e-7;
            self.curve = if value > 0.0 { -curve } else { curve };
            for frame in &mut frames[start..end] {
                bend(&mut frame[index], self.curve);
            }
            if begins_before && peak >= 2 {
                // Goes on where the last frames ended.
                let mut offset = first - frames[0][index];
                let step = offset / peak as f32;
                for frame in &mut frames[done..peak] {
                    offset -= step;
                    frame[index] = (frame[index] + offset).clamp(-1.0, 1.0);
                }
            }
            done = end;
            if done == frames.len() {
                return;
            }
        }
        self.curve = 0.0;
    }
}

/// `op_stereo_filter` for more than two channels. Returns the count of frames.
fn mix_to_stereo(frames: &mut [f32], channels: usize) -> usize {
    let Some(sides) = channels.checked_sub(3).and_then(|index| SIDES.get(index)) else {
        return 0;
    };
    let count = frames.len() / channels;
    for index in 0..count {
        let mut mixed = [0.0; 2];
        for (value, sides) in frames[index * channels..].iter().zip(*sides) {
            mixed[0] += sides[0] * value;
            mixed[1] += sides[1] * value;
        }
        frames[2 * index..2 * index + 2].copy_from_slice(&mixed);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(values: &[f32]) -> (Vec<f32>, f32) {
        let mut frames = values.iter().map(|&value| [value]).collect::<Vec<_>>();
        let mut channel = Channel::default();
        channel.limit(&mut frames, 0);
        (frames.concat(), channel.curve)
    }

    #[test]
    fn loud_waves_are_bent() {
        let quiet = [0.5, 1.0, -1.0, 0.3];
        assert_eq!(limit(&quiet), (quiet.to_vec(), 0.0));
        // From 1.5 to 1.0: the curve is -0.5 / 1.5^2.
        let (values, curve) = limit(&[-0.5, 0.9, 1.5, 0.9, -0.5]);
        assert_eq!((values[0], values[4], curve), (-0.5, -0.5, 0.0));
        assert!((values[2] - 1.0).abs() < 1e-6 && values[2] <= 1.0);
        assert!((values[1] - 0.72).abs() < 1e-6 && values[1] == values[3]);
        // The wave goes on in the next frames.
        let (_, curve) = limit(&[-0.5, 0.5, -1.5]);
        assert!((curve - 2.0 / 9.0).abs() < 1e-6);
        assert_eq!(limit(&[7.0, f32::NAN]).0.len(), 2);
        assert_eq!(limit(&[]), (vec![], 0.0));
    }

    #[test]
    fn silence_stays_silent() {
        let mut output = Output::default();
        output.restart(1);
        let mut samples = [1; 400];
        output.write(&mut [0.0; 400], 2, &mut samples);
        assert_eq!(samples, [0; 400]);
        // The noise begins with the first sound.
        let mut frames = [0.0; 200];
        frames[0] = 0.5;
        output.write(&mut frames, 2, &mut samples[..200]);
        assert!(samples[2..34].iter().any(|&sample| sample != 0));
        assert!(samples[100..200].iter().all(|&sample| sample == 0));
    }

    #[test]
    fn all_channels_are_heard_on_two_sides() {
        let mut output = Output::default();
        let mut samples = [0; 4];
        output.write(&mut [0.5, -0.5], 1, &mut samples);
        assert_eq!((samples[0], samples[2]), (samples[1], samples[3]));
        assert!((samples[0] - 16376).abs() < 3 && (samples[2] + 16376).abs() < 3);
        for channels in 3..=8 {
            let mut frames = vec![0.0; 2 * channels];
            frames[channels] = 0.5;
            assert_eq!(mix_to_stereo(&mut frames, channels), 2);
            assert_eq!(
                frames[..4],
                [0.0, 0.0, SIDES[channels - 3][0][0] * 0.5, 0.0]
            );
        }
    }
}
