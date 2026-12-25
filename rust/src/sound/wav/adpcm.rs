//! MS ADPCM and IMA ADPCM: `drwav_read_pcm_frames_s16__msadpcm` and `__ima`.
//!
//! Ported from dr_wav 0.14.6 by David Reid (public domain or MIT No Attribution), with its
//! tables.
//!
//! As there, blocks are read from where the file is, also past the end of the data chunk,
//! until all frames are read. A damaged block ends a read but not the decoder, whose state
//! the next read after a rewind goes on with if no frame was read before.

use std::io::{Seek, SeekFrom};

use super::read_up_to;
use crate::files::Stream;

/// Where the frames of one read go
pub struct Frames<'a> {
    /// Room for whole frames
    pub out: &'a mut [i16],
    /// Frames written to `out`
    pub done: usize,
    /// 1 or 2
    pub channels: usize,
    /// Frames of the sound that are read, and how many it has
    pub position: &'a mut u64,
    pub end: u64,
}

impl Frames<'_> {
    fn is_full(&self) -> bool {
        (self.done + 1) * self.channels > self.out.len()
    }

    /// Takes frames from the end of `cache`, `left` of which are not written yet.
    fn write(&mut self, cache: &[i16], left: &mut usize) {
        let room = self.out.len() / self.channels - self.done;
        let missing = self.end.saturating_sub(*self.position);
        let count = (*left)
            .min(room)
            .min(missing.try_into().unwrap_or(usize::MAX));
        let from = cache.len() - *left * self.channels;
        let size = count * self.channels;
        self.out[self.done * self.channels..][..size].copy_from_slice(&cache[from..from + size]);
        self.done += count;
        *self.position += count as u64;
        *left -= count;
    }
}

const ADAPTATION: [i64; 16] = [
    230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
];
const COEFFICIENTS: [(i32, i32); 7] = [
    (256, 0),
    (512, -256),
    (0, 0),
    (192, 64),
    (240, 0),
    (460, -208),
    (392, -232),
];

/// One channel of a block of MS ADPCM
#[derive(Clone, Copy, Default)]
struct MsChannel {
    predictor: u8,
    delta: i32,
    /// The last two samples, the older one first
    previous: [i32; 2],
}

impl MsChannel {
    /// `None` if the block names a predictor that does not exist.
    fn decode(&mut self, nibble: u8) -> Option<i16> {
        let &(newer, older) = COEFFICIENTS.get(usize::from(self.predictor))?;
        let [before_last, last] = self.previous;
        let prediction = (last * newer + before_last * older) >> 8;
        // The nibble as a signed number of 4 bits
        let error = i64::from(((nibble << 4) as i8) >> 4) * i64::from(self.delta);
        let sample = (i64::from(prediction) + error).clamp(-32768, 32767) as i32;
        let delta = (ADAPTATION[usize::from(nibble & 0x0f)] * i64::from(self.delta)) >> 8;
        self.delta = delta.clamp(16, i64::from(i32::MAX)) as i32;
        self.previous = [last, sample];
        Some(sample as i16)
    }
}

pub struct MsAdpcm {
    pub block_align: u16,
    /// Bytes of the block that are not read yet. Wraps if a block is shorter than its header.
    block_left: u32,
    channels: [MsChannel; 2],
    /// The end of it holds the frames that are decoded and not written.
    cache: [i16; 4],
    cached: usize,
}

impl MsAdpcm {
    pub fn new(block_align: u16) -> Self {
        Self {
            block_align,
            block_left: 0,
            channels: [MsChannel::default(); 2],
            cache: [0; 4],
            cached: 0,
        }
    }

    pub fn read(&mut self, file: &mut Stream, mut frames: Frames) -> usize {
        while *frames.position < frames.end {
            if self.cached == 0 && self.block_left == 0 && !self.start_block(file, frames.channels)
            {
                break;
            }
            frames.write(&self.cache, &mut self.cached);
            if frames.is_full() {
                break;
            }
            if self.cached == 0 && self.block_left != 0 && !self.decode_byte(file, frames.channels)
            {
                break;
            }
        }
        frames.done
    }

    /// Reads the header of a block, which has two frames.
    fn start_block(&mut self, file: &mut Stream, channels: usize) -> bool {
        let mut header = [0; 14];
        let size = 7 * channels;
        if read_up_to(file, &mut header[..size]) != size {
            return false;
        }
        self.block_left = u32::from(self.block_align).wrapping_sub(size as u32);
        let number = |at: usize| i32::from(i16::from_le_bytes([header[at], header[at + 1]]));
        for (index, channel) in self.channels[..channels].iter_mut().enumerate() {
            // Predictors, deltas, then the newer and the older samples
            let at = channels + 2 * index;
            channel.predictor = header[index];
            channel.delta = number(at);
            channel.previous = [number(at + 4 * channels), number(at + 2 * channels)];
            // Both are numbers of 16 bits from the header
            self.cache[4 - 2 * channels + index] = channel.previous[0] as i16;
            self.cache[4 - channels + index] = channel.previous[1] as i16;
        }
        self.cached = 2;
        self.channels[..channels]
            .iter()
            .all(|channel| usize::from(channel.predictor) < COEFFICIENTS.len())
    }

    /// Two samples: of one channel after each other, or one of each.
    fn decode_byte(&mut self, file: &mut Stream, channels: usize) -> bool {
        let mut byte = [0];
        if read_up_to(file, &mut byte) != 1 {
            return false;
        }
        self.block_left = self.block_left.wrapping_sub(1);
        let [byte] = byte;
        let [left, right] = &mut self.channels;
        let Some(first) = left.decode(byte >> 4) else {
            return false;
        };
        let second = if channels == 1 { left } else { right };
        let Some(second) = second.decode(byte & 0x0f) else {
            return false;
        };
        self.cache[2..].copy_from_slice(&[first, second]);
        self.cached = 3 - channels;
        true
    }
}

const INDEX_STEPS: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];
#[rustfmt::skip]
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
    66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
    408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707,
    1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132,
    7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623,
    27086, 29794, 32767,
];

#[derive(Clone, Copy, Default)]
struct ImaChannel {
    predictor: i32,
    /// Into [`STEPS`], never outside of it
    index: usize,
}

impl ImaChannel {
    fn decode(&mut self, nibble: u8) -> i16 {
        let step = STEPS[self.index];
        let mut change = step >> 3;
        if nibble & 1 != 0 {
            change += step >> 2;
        }
        if nibble & 2 != 0 {
            change += step >> 1;
        }
        if nibble & 4 != 0 {
            change += step;
        }
        if nibble & 8 != 0 {
            change = -change;
        }
        self.predictor = (self.predictor + change).clamp(-32768, 32767);
        let index = self.index as i32 + INDEX_STEPS[usize::from(nibble & 0x0f)];
        self.index = index.clamp(0, STEPS.len() as i32 - 1) as usize;
        self.predictor as i16
    }
}

pub struct ImaAdpcm {
    pub block_align: u16,
    /// Bytes of the block that are not read yet. Wraps if a block does not fit to its groups,
    /// and the block goes on to the end of the file.
    block_left: u32,
    channels: [ImaChannel; 2],
    /// The end of it holds the frames that are decoded and not written.
    cache: [i16; 16],
    cached: usize,
}

impl ImaAdpcm {
    pub fn new(block_align: u16) -> Self {
        Self {
            block_align,
            block_left: 0,
            channels: [ImaChannel::default(); 2],
            cache: [0; 16],
            cached: 0,
        }
    }

    pub fn read(&mut self, file: &mut Stream, mut frames: Frames) -> usize {
        while *frames.position < frames.end {
            if self.cached == 0 && self.block_left == 0 && !self.start_block(file, frames.channels)
            {
                break;
            }
            frames.write(&self.cache, &mut self.cached);
            if frames.is_full() {
                break;
            }
            if self.cached == 0 && self.block_left != 0 && !self.decode_group(file, frames.channels)
            {
                break;
            }
        }
        frames.done
    }

    /// Reads the header of a block, which has one frame.
    fn start_block(&mut self, file: &mut Stream, channels: usize) -> bool {
        let mut header = [0; 8];
        let size = 4 * channels;
        if read_up_to(file, &mut header[..size]) != size {
            return false;
        }
        // `Header` opens no file whose blocks are as short as their headers
        self.block_left = u32::from(self.block_align).saturating_sub(size as u32);
        let headers = header[..size].as_chunks::<4>().0;
        if headers
            .iter()
            .any(|header| usize::from(header[2]) >= STEPS.len())
        {
            // Skips the block
            let _ = file.seek(SeekFrom::Current(self.block_left.into()));
            self.block_left = 0;
            return false;
        }
        for (index, header) in headers.iter().enumerate() {
            let sample = i16::from_le_bytes([header[0], header[1]]);
            self.channels[index] = ImaChannel {
                predictor: sample.into(),
                index: header[2].into(),
            };
            self.cache[16 - channels + index] = sample;
        }
        self.cached = 1;
        true
    }

    /// Eight frames: 4 bytes for each channel.
    fn decode_group(&mut self, file: &mut Stream, channels: usize) -> bool {
        self.cached = 8;
        let start = self.cache.len() - 8 * channels;
        for index in 0..channels {
            let mut bytes = [0; 4];
            if read_up_to(file, &mut bytes) != 4 {
                self.cached = 0;
                return false;
            }
            self.block_left = self.block_left.wrapping_sub(4);
            let channel = &mut self.channels[index];
            for (number, byte) in bytes.into_iter().enumerate() {
                let at = start + index + 2 * number * channels;
                self.cache[at] = channel.decode(byte & 0x0f);
                self.cache[at + channels] = channel.decode(byte >> 4);
            }
        }
        true
    }
}
