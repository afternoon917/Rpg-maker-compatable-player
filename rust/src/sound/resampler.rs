//! Brings a sound to the rate of the loudspeaker and to its pitch: `src/audio_resampler.cpp`
//! with libspeexdsp, for the 16 bit samples that all decoders give.

use super::Broken;
use super::decoder::Decoder;
use super::speex::Speex;

/// `Quality::Low`, which all callers of the original leave as it is
const QUALITY: usize = 0;
/// Samples that are read ahead: `internal_buffer`
const BUFFER_SAMPLES: usize = 512;
const STANDARD_PITCH: i32 = 100;

/// A decoder whose samples have the rate and the channels that the mixer wants
pub struct Resampler {
    decoder: Decoder,
    speex: Speex,
    /// Of the decoder
    channels: usize,
    input_rate: u32,
    output_rate: u32,
    /// The ratio of rates that `speex` was last asked for
    ratio: (u32, u32),
    pitch: i32,
    is_pitch_of_decoder: bool,
    is_mono_to_stereo: bool,
    /// Input of `speex`
    buffer: [i16; BUFFER_SAMPLES],
    /// Frames of the buffer that `speex` has not used yet
    unused: usize,
    is_finished: bool,
}

impl Resampler {
    /// `Open`. `None` for a sound without channels or rate.
    pub fn new(mut decoder: Decoder) -> Option<Self> {
        decoder.keep_format();
        let format = decoder.format();
        let (channels, rate) = (format.channels, format.rate);
        let mut speex = Speex::new(channels, rate, rate, QUALITY)?;
        speex.skip_zeros();
        Some(Self {
            decoder,
            speex,
            channels,
            input_rate: rate,
            output_rate: rate,
            ratio: (rate, rate),
            pitch: STANDARD_PITCH,
            is_pitch_of_decoder: false,
            is_mono_to_stereo: false,
            buffer: [0; BUFFER_SAMPLES],
            unused: 0,
            is_finished: false,
        })
    }

    /// `SetFormat` with stereo
    pub fn set_rate(&mut self, rate: u32) {
        self.output_rate = rate;
        self.is_mono_to_stereo = self.channels == 1;
    }

    /// Percent
    pub fn set_pitch(&mut self, pitch: i32) {
        self.is_pitch_of_decoder = self.decoder.set_pitch(pitch);
        self.pitch = pitch;
    }

    /// Volume, fades, loops and position are those of the decoder.
    pub fn decoder(&self) -> &Decoder {
        &self.decoder
    }

    pub fn decoder_mut(&mut self) -> &mut Decoder {
        &mut self.decoder
    }

    /// Channels of [`Resampler::read`]: 2 or more after [`Resampler::set_rate`]
    pub fn channels(&self) -> usize {
        if self.is_mono_to_stereo {
            2
        } else {
            self.channels
        }
    }

    /// `Decode`: fills all of `samples`, with silence after the end. Returns how many belong to
    /// the sound.
    pub fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        let room = if self.is_mono_to_stereo {
            samples.len() / 2
        } else {
            samples.len()
        };
        let is_same_rate = self.input_rate == self.output_rate
            && (self.pitch == STANDARD_PITCH || self.is_pitch_of_decoder);
        let target = &mut samples[..room];
        let read = if is_same_rate {
            self.read_same_rate(target)
        } else {
            self.read_resampled(target)
        };
        let Ok(mut read) = read else {
            samples.fill(0);
            return Err(Broken);
        };
        if self.is_mono_to_stereo && read > 0 {
            // From the back, in place. As in the original the first frame is left out: its left
            // sample is in place, and its right one is the second sample of the mono sound. With
            // one sample alone it is what the caller had there.
            for index in (1..read).rev() {
                let sample = samples[index];
                samples[2 * index] = sample;
                samples[2 * index + 1] = sample;
            }
            read *= 2;
        }
        // One frame of a mono sound gives 2 samples, also if `samples` had no room for both
        let end = read.min(samples.len());
        samples[end..].fill(0);
        Ok(end)
    }

    pub fn is_finished(&self) -> bool {
        self.is_finished
    }

    /// `FillBufferSameRate`
    fn read_same_rate(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        let whole = samples.len() - samples.len() % self.channels;
        let read = pull(&mut self.decoder, &mut samples[..whole]);
        self.is_finished = self.decoder.is_finished();
        read
    }

    /// `FillBufferDifferentRate`
    fn read_resampled(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        let channels = self.channels;
        // Whole frames. None with more channels than the buffer has samples.
        let capacity = BUFFER_SAMPLES - BUFFER_SAMPLES % channels;
        let mut frames_left = samples.len() / channels;
        let mut written = 0;
        let mut fresh = 0;
        while frames_left > 0 {
            // More than the buffer holds only after input that the original reads from beyond it
            let unused = self.unused.min(capacity / channels);
            let empty = capacity - unused * channels;
            // The original takes the unused frames from the end of the buffer, which is where
            // they are only if it was full.
            self.buffer.copy_within(empty..capacity, 0);
            // Without room it counts what was read before once more
            if empty > 0 {
                let target = &mut self.buffer[capacity - empty..capacity];
                fresh = pull(&mut self.decoder, target)?;
            }
            let input_frames = fresh / channels + unused;
            self.update_ratio();
            if self.speex.has_failed() {
                return Err(Broken);
            }
            // The original stutters if the output may be longer than the input
            let wanted = input_frames.min(frames_left);
            let input = &self.buffer[..(input_frames * channels).min(BUFFER_SAMPLES)];
            let output = &mut samples[written * channels..][..wanted * channels];
            let (used, count) = self.speex.process(input, output);
            self.unused = input_frames - used;
            frames_left -= count;
            written += count;
            if input_frames == 0 || count == 0 {
                self.is_finished = true;
                return Ok(samples.len() - frames_left * channels);
            }
        }
        // Also what does not make up a whole frame
        Ok(samples.len())
    }

    /// Tells `speex` about a new pitch or rate.
    fn update_ratio(&mut self) {
        let ratio = if self.is_pitch_of_decoder {
            (self.input_rate, self.output_rate)
        } else {
            // With the overflow of the original
            (
                self.input_rate.wrapping_mul(self.pitch as u32),
                self.output_rate.wrapping_mul(STANDARD_PITCH as u32),
            )
        };
        if self.ratio != ratio {
            self.speex
                .set_rate(ratio.0, ratio.1, self.input_rate, self.output_rate);
            self.ratio = ratio;
        }
    }
}

/// `DecodeAndConvertInt16`: nothing more is asked of a decoder that has finished.
fn pull(decoder: &mut Decoder, samples: &mut [i16]) -> Result<usize, Broken> {
    if decoder.is_finished() {
        return Ok(0);
    }
    decoder.read(samples)
}

#[cfg(test)]
mod tests;
