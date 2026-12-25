//! The samples of one frame, with the frame decoder of the crate `nanomp3-core` (a port of
//! minimp3), and around it what mpg123 does with frames that are not in order: `decode_the_frame`
//! and `III_get_side_info` of mpg123's `layer3.c`.
//!
//! `nanomp3-core` 0.2 is under MIT or Apache-2.0. What follows mpg123 1.34.1 (Michael Hipp,
//! Thomas Orgis and the mpg123 project) is under its licence, the LGPL 2.1.

use nanomp3_core::{Decoder, MAX_SAMPLES_PER_FRAME};

use super::header::{Header, MAX_BODY};

/// The most samples of a frame, of all channels
pub const MAX_SAMPLES: usize = MAX_SAMPLES_PER_FRAME;

/// The crate finds the size of free format frames only below this.
const FREE_FORMAT_LIMIT: usize = 2304;

pub struct FrameDecoder {
    core: Box<Decoder>,
    /// Bytes of earlier frames that the next layer III frame can use
    reservoir: usize,
    /// What the crate gets
    input: Vec<u8>,
    output: Box<[f32; MAX_SAMPLES]>,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self {
            core: Box::new(Decoder::new()),
            reservoir: 0,
            input: Vec::with_capacity(2 * (4 + MAX_BODY) + 5),
            output: Box::new([0.0; MAX_SAMPLES]),
        }
    }

    /// As at the start of a stream
    pub fn reset(&mut self) {
        *self.core = Decoder::new();
        self.reservoir = 0;
    }

    pub fn lose_reservoir(&mut self) {
        self.reservoir = 0;
    }

    /// Writes the samples of the frame into `samples`, which has the length of a frame and holds
    /// zeros. They stay where nothing can be decoded.
    pub fn decode(&mut self, header: Header, body: &[u8], samples: &mut [i16]) {
        // Frames that the crate does not know stay silent. It must not get them: it would look
        // for other headers inside of them, past the guards below.
        let is_unknown = header.is_mpeg25() && header.layer() != 3
            || header.is_free_format() && body.len() + 4 >= FREE_FORMAT_LIMIT;
        if is_unknown {
            return;
        }
        let mut head = header.bytes();
        // The crate knows only the usual sync words
        head[1] = if header.is_mpeg25() {
            0xe0 | head[1] & 7
        } else {
            head[1] | 0xf0
        };
        self.input.clear();
        self.input.extend_from_slice(&head);
        self.input.extend_from_slice(body);
        let is_heard = header.layer() != 3 || self.prepare_side_info(header);
        if header.is_free_format() {
            // The crate finds the size of such frames by the headers behind them
            self.input.extend_from_within(..);
            self.input.extend_from_slice(&head);
            self.input.push(0);
        }
        let (_, result) = self.core.decode(&self.input, &mut self.output[..]);
        let Ok(info) = result else { return };
        if !is_heard {
            return;
        }
        let count = info.samples_produced * usize::from(info.channels.num());
        for (sample, &value) in samples.iter_mut().zip(self.output.iter().take(count)) {
            // As mpg123 without accurate rounding: clipped, then cut towards zero
            *sample = (value * 32768.0).clamp(-32768.0, 32767.0) as i16;
        }
    }

    /// Changes the side info of the layer III frame in `input` to what mpg123 makes of it, and
    /// keeps count of the reservoir. False if mpg123 gives up on the frame.
    fn prepare_side_info(&mut self, header: Header) -> bool {
        let side_len = header.side_info_len();
        let Some(frame) = self.input.get_mut(4..) else {
            return false;
        };
        let Some(main_len) = frame.len().checked_sub(side_len) else {
            return false;
        };
        let side = &mut frame[if header.has_crc() { 2 } else { 0 }..side_len];
        let begin_bits = if header.is_lsf() { 8 } else { 9 };
        let begin = get_bits(side, 0, begin_bits) as usize;
        let reservoir = self.reservoir;
        let most = if header.is_lsf() { 255 } else { 511 };
        self.reservoir = (reservoir + main_len).min(most);

        if begin > reservoir {
            // Too little is there: a frame of silence, which keeps what is there
            side.fill(0);
            set_bits(side, 0, begin_bits, reservoir as u32);
            return true;
        }

        let channels = header.channels();
        let (granules, mut at, granule_bits) = if header.is_lsf() {
            (1, 8 + channels, 63)
        } else {
            (2, 9 + if channels == 1 { 5 } else { 3 } + 4 * channels, 59)
        };
        let mut used = 0;
        let mut is_valid = true;
        for _ in 0..granules * channels {
            used += get_bits(side, at, 12) as usize;
            if get_bits(side, at + 12, 9) > 288 {
                set_bits(side, at + 12, 9, 288);
            }
            // Window switching with the block type of a normal window
            let switching = at + 29 + if header.is_lsf() { 9 } else { 4 };
            if get_bits(side, switching, 1) == 1 && get_bits(side, switching + 1, 2) == 0 {
                is_valid = false;
            }
            // The crate indexes out of bounds with mixed blocks at 8000 Hz: they are decoded as
            // short blocks (mpg123 has its own result for them)
            if header.rate() == 8000 && get_bits(side, switching, 1) == 1 {
                set_bits(side, switching + 3, 1, 0);
            }
            at += granule_bits;
        }
        if !is_valid || used > (begin + main_len) * 8 {
            side.fill(0);
            set_bits(side, 0, begin_bits, begin as u32);
            return false;
        }
        true
    }
}

fn get_bits(bytes: &[u8], at: usize, count: usize) -> u32 {
    (at..at + count).fold(0, |value, bit| {
        let byte = bytes.get(bit / 8).copied().unwrap_or(0);
        value << 1 | u32::from(byte >> (7 - bit % 8) & 1)
    })
}

fn set_bits(bytes: &mut [u8], at: usize, count: usize, value: u32) {
    for i in 0..count {
        let bit = at + i;
        if let Some(byte) = bytes.get_mut(bit / 8) {
            let mask = 0x80 >> (bit % 8);
            if value >> (count - 1 - i) & 1 != 0 {
                *byte |= mask;
            } else {
                *byte &= !mask;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 8000 Hz mono with a mixed block, on which the crate alone indexes out of bounds
    #[test]
    fn mixed_block_at_8000_hz_does_not_panic() {
        let header = Header::new(0xffe3_28c0).unwrap();
        assert_eq!(header.rate(), 8000);
        let mut body = vec![0x55; header.body_len()];
        body[..header.side_info_len()].fill(0);
        // In the side info: a long part, many big values, window switching, short and mixed
        set_bits(&mut body, 9, 12, 1000);
        set_bits(&mut body, 21, 9, 288);
        set_bits(&mut body, 30, 8, 180);
        set_bits(&mut body, 47, 4, 0b1101);
        set_bits(&mut body, 51, 10, 0b00001_00001);
        let mut samples = [0; 576];
        let mut decoder = FrameDecoder::new();
        for _ in 0..3 {
            decoder.decode(header, &body, &mut samples);
        }
    }
}
