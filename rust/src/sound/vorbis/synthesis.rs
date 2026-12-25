//! From the packets of a Vorbis stream to samples: the blocks are laid over each other.
//!
//! After `block.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD licence.

use super::blocks::BlockDecoder;
use super::headers::Headers;
use super::mdct::window;
use crate::sound::ogg::loops::round;
use crate::sound::ogg::{Packet, known};

/// What the counting needs of a packet
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub size: u16,
    pub number: i64,
    pub granule: Option<i64>,
    pub is_last: bool,
}

impl Block {
    pub fn new(size: u16, packet: &Packet) -> Self {
        Self {
            size,
            number: packet.number,
            granule: packet.granule,
            is_last: packet.is_last,
        }
    }
}

/// The decoder of a stream, `vorbis_dsp_state`
pub struct Synthesis {
    decoder: BlockDecoder,
    /// For short and for long blocks, the rising half
    windows: [Vec<f32>; 2],
    /// For each channel, see [`Counter`]
    buffers: Vec<Vec<f32>>,
    counter: Counter,
}

impl Synthesis {
    /// `vorbis_synthesis_init`
    pub fn new(headers: &Headers) -> Option<Self> {
        let (channels, sizes) = (headers.format.channels, headers.block_sizes);
        Some(Self {
            decoder: BlockDecoder::new(headers.setup()?, channels, sizes),
            windows: sizes.map(|size| window(size.into())),
            buffers: vec![vec![0.0; sizes[1].into()]; channels],
            counter: Counter::new(sizes[1]),
        })
    }

    /// `vorbis_synthesis_restart`: for another place in the stream
    pub fn restart(&mut self) {
        self.counter.restart();
    }

    /// Decodes a packet. The samples of the last one have to be read before.
    /// False if it is damaged, then it counts as not there.
    pub fn decode(&mut self, block: Block, bytes: &[u8]) -> bool {
        let Some(blocks) = self.decoder.decode(bytes) else {
            return false;
        };
        let last_size = self.counter.size;
        if self.counter.add(block, true) {
            let base = self.counter.base as usize;
            let half = self.counter.half as usize;
            for (buffer, block) in self.buffers.iter_mut().zip(blocks) {
                let (first, second) = buffer.split_at_mut(half);
                let (sums, rest) = if base == 0 {
                    (first, second)
                } else {
                    (second, first)
                };
                let (left, right) = block.split_at(block.len() / 2);
                overlap(sums, left, usize::from(last_size) / 2, &self.windows);
                rest[..right.len()].copy_from_slice(right);
            }
        }
        true
    }

    /// Only counts a packet: `vorbis_synthesis_trackonly`
    pub fn skip(&mut self, block: Block) {
        self.counter.add(block, false);
    }

    /// Frames that can be read
    pub fn waiting(&self) -> usize {
        self.counter.waiting()
    }

    /// Writes as many frames as there is room for, up to those that are waiting.
    pub fn read(&mut self, samples: &mut [i16]) {
        let channels = self.buffers.len();
        let count = (samples.len() / channels).min(self.waiting());
        let start = self.counter.first.max(0) as usize;
        for (channel, buffer) in self.buffers.iter().enumerate() {
            let samples = samples[channel..].iter_mut().step_by(channels);
            for (sample, &value) in samples.zip(&buffer[start..start + count]) {
                *sample = to_sample(value);
            }
        }
        self.leave_out(count);
    }

    /// Goes over some of the frames that are waiting.
    pub fn leave_out(&mut self, frames: usize) {
        self.counter.first += frames as i32;
    }
}

/// The part of `vorbis_synthesis_blockin` that lays the first half of a block over the second
/// half of the last one, which had the size `last` and is in `sums`.
fn overlap(sums: &mut [f32], block: &[f32], last: usize, windows: &[Vec<f32>; 2]) {
    let [short, long] = windows;
    let is_long = |size: usize| size == long.len();
    let (window, sums, block) = match (is_long(last), is_long(block.len())) {
        (true, true) => (long, sums, block),
        (true, false) => (short, &mut sums[(long.len() - short.len()) / 2..], block),
        (false, true) => (short, sums, &block[(long.len() - short.len()) / 2..]),
        (false, false) => (short, sums, block),
    };
    let (values, rest) = block.split_at(window.len());
    let (faded, unchanged) = sums.split_at_mut(window.len());
    let factors = window.iter().zip(window.iter().rev());
    for ((sum, value), (up, down)) in faded.iter_mut().zip(values).zip(factors) {
        *sum = *sum * down + value * up;
    }
    unchanged[..rest.len()].copy_from_slice(rest);
}

/// `ov_read_filter`, with `vorbis_ftoi` as on a PC: far too loud samples become the lowest ones.
fn to_sample(sample: f32) -> i16 {
    let sample = sample * 32768.0;
    if sample < 2_147_483_648.0 {
        round(sample.clamp(-32768.0, 32767.0))
    } else {
        i16::MIN
    }
}

/// Counts the frames of the blocks and leaves out what is too much at both ends of the stream.
///
/// The numbers of frames are the positions in the buffer of the original. It has two halves
/// that take turns, of half a long block each.
struct Counter {
    half: i32,
    /// The half in which the frames of the last decoded block begin
    base: i32,
    /// The next frame to be read, -1 if nothing has been decoded since the start
    first: i32,
    /// The end of them
    end: i32,
    /// Size of the last block
    size: u16,
    /// Position in the sound after the last block, as far as it is known
    granule: Option<i64>,
    /// Frames since the start or since a gap
    count: Option<i64>,
    /// Number of the last packet
    number: Option<i64>,
}

impl Counter {
    fn new(long_block: u16) -> Self {
        let mut counter = Self {
            half: i32::from(long_block) / 2,
            base: 0,
            first: 0,
            end: 0,
            size: 0,
            granule: None,
            count: None,
            number: None,
        };
        counter.restart();
        counter
    }

    fn restart(&mut self) {
        self.base = self.half;
        self.first = -1;
        self.end = self.half;
        self.granule = None;
        self.count = None;
        self.number = None;
    }

    fn waiting(&self) -> usize {
        if self.first < 0 {
            return 0;
        }
        usize::try_from(self.end - self.first).unwrap_or(0)
    }

    /// False if the block is refused, because there are still frames of the last one.
    fn add(&mut self, block: Block, is_decoded: bool) -> bool {
        if self.first != -1 && self.first < self.end {
            return false;
        }
        let frames = i32::from(self.size / 4 + block.size / 4);
        self.size = block.size;
        if self.number.map(|number| number + 1) != Some(block.number) {
            self.granule = None;
            self.count = None;
        }
        self.number = Some(block.number);
        if is_decoded {
            self.base = self.half - self.base;
            if self.first == -1 {
                // The first block has nothing it could be laid over.
                self.first = self.half - self.base;
                self.end = self.first;
            } else {
                self.first = self.base;
                self.end = self.base + frames;
            }
        }

        // Granules of damaged files are any numbers. They are cut off as in the original.
        let frames = i64::from(frames);
        let count = self.count.map_or(0, |count| count + frames);
        self.count = Some(count);
        let granule = self.granule.map(|granule| granule.wrapping_add(frames));
        match (granule, block.granule) {
            (None, Some(granule)) if count > granule => {
                let extra = count.wrapping_sub(granule).max(0);
                if block.is_last {
                    self.cut_end(extra);
                } else {
                    // If only `skip` came before, this ends the state of having decoded nothing.
                    let first = i64::from(self.first).wrapping_add(extra) as i32;
                    self.first = first.min(self.end);
                }
            }
            (Some(expected), Some(granule)) if expected > granule && block.is_last => {
                self.cut_end(expected.wrapping_sub(granule));
            }
            _ => {}
        }
        self.granule = block.granule.or(granule.and_then(known));
        true
    }

    fn cut_end(&mut self, extra: i64) {
        let waiting = i64::from(self.end) - i64::from(self.first);
        self.end -= extra.min(waiting).max(0) as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_rounded_and_limited() {
        let samples = [0.0, 0.5 / 32768.0, 1.5 / 32768.0, 1.0, -1.0, -9.0, 70000.0];
        let expected = [0, 0, 2, 32767, -32768, -32768, -32768];
        assert_eq!(samples.map(to_sample), expected);
        assert_eq!(to_sample(f32::NAN), -32768);
    }

    /// Adds packets of long blocks, with the granule of the last one, and tells how many frames
    /// each one gave.
    fn waiting(counter: &mut Counter, start: i64, count: i64, granule: i64, end: bool) -> Vec<i32> {
        let mut waiting = Vec::new();
        for number in start..start + count {
            let is_end = number == start + count - 1;
            let block = Block {
                size: 256,
                number,
                granule: is_end.then_some(granule),
                is_last: end && is_end,
            };
            counter.add(block, true);
            waiting.push(counter.waiting() as i32);
            counter.first += counter.waiting() as i32;
        }
        waiting
    }

    #[test]
    fn both_ends_are_cut() {
        let mut counter = Counter::new(256);
        assert_eq!(waiting(&mut counter, 0, 3, 256, false), [0, 128, 128]);
        assert_eq!(waiting(&mut counter, 3, 2, 400, true), [128, 16]);
        counter.restart();
        // Something is missing at the start
        assert_eq!(waiting(&mut counter, 0, 2, 100, false), [0, 100]);
        assert_eq!(counter.granule, Some(100));
        counter.restart();
        // A single page is cut at its end
        assert_eq!(waiting(&mut counter, 0, 3, 200, true), [0, 128, 72]);
    }

    #[test]
    fn nothing_is_cut_after_a_gap() {
        let mut counter = Counter::new(256);
        waiting(&mut counter, 0, 3, 256, false);
        assert_eq!(waiting(&mut counter, 4, 1, 5000, true), [128]);
        assert_eq!(counter.count, Some(0));
    }

    #[test]
    fn damaged_granules_do_not_overflow() {
        for granule in [i64::MIN, -2, 0, i64::MAX] {
            for is_last in [false, true] {
                let mut counter = Counter::new(8192);
                waiting(&mut counter, 0, 2, granule, false);
                waiting(&mut counter, 2, 3, granule.wrapping_neg(), is_last);
                assert!(counter.waiting() <= 8192);
            }
        }
    }
}
