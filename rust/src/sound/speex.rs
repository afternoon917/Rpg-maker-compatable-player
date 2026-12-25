//! The resampler of libspeexdsp 1.2.1 (`libspeexdsp/resample.c`), for 16 bit samples and with the
//! options of the Android app: `FLOATING_POINT` and no SSE. Every result is the same as there,
//! so the types of the intermediate values and the order of the sums matter.
//!
//! Copyright (C) 2007-2008 Jean-Marc Valin
//! Copyright (C) 2008      Thorvald Natvig
//!
//! Redistribution and use in source and binary forms, with or without modification, are
//! permitted provided that the following conditions are met:
//!
//! 1. Redistributions of source code must retain the above copyright notice, this list of
//!    conditions and the following disclaimer.
//! 2. Redistributions in binary form must reproduce the above copyright notice, this list of
//!    conditions and the following disclaimer in the documentation and/or other materials
//!    provided with the distribution.
//! 3. The name of the author may not be used to endorse or promote products derived from this
//!    software without specific prior written permission.
//!
//! THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR IMPLIED WARRANTIES,
//! INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
//! PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT,
//! INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
//! TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
//! INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
//! LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
//! THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

mod filter;

use filter::{Filter, QUALITIES, Quality};

/// Frames that the filter memory takes in one step, besides those of the filter
const BUFFER_FRAMES: usize = 160;
/// Frames that are written in one step (`FIXED_STACK_ALLOC`)
const OUTPUT_STEP: usize = 1024;
/// The original takes as many channels as it gets memory for. No sound file has this many.
const MOST_CHANNELS: usize = 1024;

/// Changes the rate of samples whose channels take turns.
pub struct Speex {
    quality: &'static Quality,
    in_rate: u32,
    out_rate: u32,
    /// Input frames for [`Speex::denominator`] output frames, without a common divisor
    numerator: u32,
    denominator: u32,
    filter: Filter,
    channels: Vec<Channel>,
    /// The last input samples of each channel, [`Speex::stride`] for each
    memory: Vec<f32>,
    stride: usize,
    /// It has processed samples: then a new filter has to take over the memory.
    is_started: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Channel {
    /// Where the next output sample begins in the input
    position: i32,
    /// And how much after that, in parts of [`Speex::denominator`]
    fraction: u32,
    /// Samples in the memory that a shorter filter has no use for. They are input that is still
    /// to be processed.
    magic: usize,
}

impl Speex {
    /// `speex_resampler_init`. `None` if one of the numbers is 0.
    pub fn new(channels: usize, in_rate: u32, out_rate: u32, quality: usize) -> Option<Self> {
        if channels == 0 || channels > MOST_CHANNELS || in_rate == 0 || out_rate == 0 {
            return None;
        }
        let divisor = greatest_common_divisor(in_rate, out_rate);
        let mut speex = Self {
            quality: QUALITIES.get(quality)?,
            in_rate,
            out_rate,
            numerator: in_rate / divisor,
            denominator: out_rate / divisor,
            filter: Filter::default(),
            channels: vec![Channel::default(); channels],
            memory: Vec::new(),
            stride: 0,
            is_started: false,
        };
        speex.update_filter();
        (!speex.has_failed()).then_some(speex)
    }

    /// `speex_resampler_set_rate_frac`
    pub fn set_rate(&mut self, numerator: u32, denominator: u32, in_rate: u32, out_rate: u32) {
        let is_same = (self.in_rate, self.out_rate) == (in_rate, out_rate)
            && (self.numerator, self.denominator) == (numerator, denominator);
        if numerator == 0 || denominator == 0 || is_same {
            return;
        }
        let old_denominator = self.denominator;
        let divisor = greatest_common_divisor(numerator, denominator);
        (self.in_rate, self.out_rate) = (in_rate, out_rate);
        self.numerator = numerator / divisor;
        self.denominator = denominator / divisor;
        for channel in &mut self.channels {
            let fraction = multiply_fraction(channel.fraction, self.denominator, old_denominator);
            // The original gives up here, with the new rates and the old filter. That happens
            // with large denominators.
            let Some(fraction) = fraction else {
                return;
            };
            channel.fraction = fraction.min(self.denominator - 1);
        }
        self.update_filter();
    }

    /// `speex_resampler_skip_zeros`
    pub fn skip_zeros(&mut self) {
        let position = (self.filter.length / 2) as i32;
        for channel in &mut self.channels {
            channel.position = position;
        }
    }

    /// There is no filter for the rates: the output is silence, and the original reports an
    /// error for each call of [`Speex::process`].
    pub fn has_failed(&self) -> bool {
        self.filter.is_missing()
    }

    /// `speex_resampler_process_interleaved_int`: returns the frames that it has used and those
    /// that it has written.
    pub fn process(&mut self, input: &[i16], output: &mut [i16]) -> (usize, usize) {
        let channels = self.channels.len();
        let input_frames = input.len() / channels;
        let output_frames = output.len() / channels;
        let mut done = (0, 0);
        for channel in 0..channels {
            done = self.process_channel(channel, input_frames, input, output_frames, output);
        }
        done
    }

    /// `speex_resampler_process_int`
    fn process_channel(
        &mut self,
        channel: usize,
        input_frames: usize,
        input: &[i16],
        output_frames: usize,
        output: &mut [i16],
    ) -> (usize, usize) {
        let channels = self.channels.len();
        let (mut used, mut written) = (0, 0);
        while used < input_frames && written < output_frames {
            let step = (output_frames - written).min(OUTPUT_STEP);
            let magic = self.channels[channel].magic;
            let mut sink = |index: usize, sample: f32| {
                let index = (written + index) * channels + channel;
                if let Some(output) = output.get_mut(index) {
                    *output = to_sample(sample);
                }
            };
            let from_magic = if magic > 0 {
                self.process_magic(channel, step, &mut sink)
            } else {
                0
            };
            let (mut count, mut produced) = (0, 0);
            if self.channels[channel].magic == 0 {
                let start = self.filter.length - 1;
                count = (input_frames - used).min(self.stride - start);
                let memory = &mut self.memory[channel * self.stride..][..self.stride];
                let input = input.iter().skip(used * channels + channel);
                for (kept, &sample) in memory[start..][..count]
                    .iter_mut()
                    .zip(input.step_by(channels))
                {
                    *kept = f32::from(sample);
                }
                let mut sink = |index, sample| sink(from_magic + index, sample);
                (count, produced) =
                    self.process_memory(channel, count, step - from_magic, &mut sink);
            }
            used += count;
            written += from_magic + produced;
            // The original would not come to an end here
            let is_stuck = count == 0 && from_magic + produced == 0;
            if is_stuck && self.channels[channel].magic == magic {
                break;
            }
        }
        (used, written)
    }

    /// `speex_resampler_magic`: processes the samples that are left over in the memory.
    fn process_magic(
        &mut self,
        channel: usize,
        output_frames: usize,
        sink: &mut impl FnMut(usize, f32),
    ) -> usize {
        let magic = self.channels[channel].magic;
        let (used, written) = self.process_memory(channel, magic, output_frames, sink);
        let rest = magic.saturating_sub(used);
        self.channels[channel].magic = rest;
        if rest > 0 {
            let start = channel * self.stride + self.filter.length - 1;
            move_samples(&mut self.memory, start + used, start, rest);
        }
        written
    }

    /// `speex_resampler_process_native`: filters what is in the memory of a channel, which has
    /// `input_frames` new samples. Returns how many of them are used up and how many are written.
    fn process_memory(
        &mut self,
        channel: usize,
        input_frames: usize,
        output_frames: usize,
        sink: &mut impl FnMut(usize, f32),
    ) -> (usize, usize) {
        self.is_started = true;
        let memory = &self.memory[channel * self.stride..][..self.stride];
        let state = &mut self.channels[channel];
        let written = self.filter.run(
            memory,
            input_frames,
            (&mut state.position, &mut state.fraction),
            self.denominator,
            output_frames,
            sink,
        );
        let used = usize::try_from(state.position).map_or(0, |end| end.min(input_frames));
        state.position -= used as i32;
        let start = channel * self.stride;
        move_samples(
            &mut self.memory,
            start + used,
            start,
            self.filter.length - 1,
        );
        (used, written)
    }

    /// `update_filter`: makes the filter for the rates and lets it take over the memory.
    fn update_filter(&mut self) {
        let old_length = self.filter.length;
        let old_stride = self.stride;
        if !self
            .filter
            .update(self.quality, self.numerator, self.denominator)
        {
            return;
        }
        let length = self.filter.length;
        let stride = length - 1 + BUFFER_FRAMES;
        if stride > self.stride {
            self.stride = stride;
            self.memory.resize(self.channels.len() * stride, 0.0);
        }
        if !self.is_started {
            self.memory.fill(0.0);
        } else if length > old_length {
            // From the last channel on, as their places may have moved up
            for index in (0..self.channels.len()).rev() {
                self.lengthen(index, old_length, old_stride);
            }
        } else if length < old_length {
            let dropped = (old_length - length) / 2;
            for (index, channel) in self.channels.iter_mut().enumerate() {
                let start = index * self.stride;
                let count = length - 1 + dropped + channel.magic;
                move_samples(&mut self.memory, start + dropped, start, count);
                channel.magic += dropped;
            }
        }
    }

    /// The part of `update_filter` for a filter that has become longer
    fn lengthen(&mut self, index: usize, old_length: usize, old_stride: usize) {
        let channel = &mut self.channels[index];
        let length = self.filter.length;
        let start = index * self.stride;
        // First the left over samples go back into the history, as if nothing had happened
        let magic = channel.magic;
        let history = old_length + 2 * magic;
        let count = old_length - 1 + magic;
        move_samples(&mut self.memory, index * old_stride, start + magic, count);
        silence(&mut self.memory, start, magic);
        channel.magic = 0;
        if length > history {
            let added = length - history;
            move_samples(&mut self.memory, start, start + added, history - 1);
            silence(&mut self.memory, start, added);
            channel.position = channel.position.wrapping_add((added / 2) as i32);
        } else {
            // Not all of them are needed
            channel.magic = (history - length) / 2;
            let count = length - 1 + channel.magic;
            move_samples(&mut self.memory, start + channel.magic, start, count);
        }
    }
}

/// Like `memmove`. What does not fit stays as it is.
fn move_samples(memory: &mut [f32], from: usize, to: usize, count: usize) {
    if from.max(to).saturating_add(count) <= memory.len() {
        memory.copy_within(from..from + count, to);
    }
}

fn silence(memory: &mut [f32], start: usize, count: usize) {
    if let Some(samples) = memory.get_mut(start..start + count) {
        samples.fill(0.0);
    }
}

/// `WORD2INT`
fn to_sample(value: f32) -> i16 {
    if value < -32767.5 {
        i16::MIN
    } else if value > 32766.5 {
        i16::MAX
    } else {
        // `floor`, which is a call of the math library on some processors
        let value = 0.5 + f64::from(value);
        let toward_zero = value as i32;
        (toward_zero - i32::from(f64::from(toward_zero) > value)) as i16
    }
}

/// `compute_gcd`
fn greatest_common_divisor(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `multiply_frac`: `value * numerator / denominator`, `None` if the original finds that too large.
fn multiply_fraction(value: u32, numerator: u32, denominator: u32) -> Option<u32> {
    let major = value / denominator;
    let remain = value % denominator;
    let part = remain.checked_mul(numerator)? / denominator;
    major.checked_mul(numerator)?.checked_add(part)
}

#[cfg(test)]
mod tests;
