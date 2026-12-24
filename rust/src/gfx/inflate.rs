//! Decompresses like zlib 1.3 when it is called for one line of an image after the other.
//!
//! This is for damaged PNG files, where the message on the screen depends on what zlib finds
//! first. It is slower than the crate that reads all other files.

/// Why the decompression stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// More input is necessary
    Input,
    /// All output that was asked for is there
    Output,
    /// This was the end of the compressed data
    End,
    Damaged(&'static str),
}

type Result<T = ()> = std::result::Result<T, Stop>;

const MAX_BITS: usize = 15;

#[derive(Default)]
pub struct Inflater {
    input: Vec<u8>,
    /// Whether all of the input was read, maybe without being used
    is_empty: bool,
    pub output: Vec<u8>,
    /// Number of bits that are done
    position: usize,
    state: State,
    is_last_block: bool,
    codes: Codes,
    distance_codes: Codes,
    /// How far distances go back at most
    window: usize,
    /// Number of bytes of `output` that were there when the call began
    start: usize,
}

#[derive(Clone, Copy, Default)]
enum State {
    #[default]
    Header,
    Block,
    Stored(usize),
    Code,
    Literal(u8),
    Match {
        length: usize,
        distance: usize,
    },
    Checksum,
    Done,
}

impl Inflater {
    pub fn add_input(&mut self, bytes: &[u8]) {
        self.input.extend(bytes);
        self.is_empty = bytes.is_empty();
    }

    /// Whether the next call needs more input.
    pub fn is_empty(&self) -> bool {
        self.is_empty || self.position.div_ceil(8) == self.input.len()
    }

    pub fn input_length(&self) -> usize {
        self.input.len()
    }

    pub fn is_done(&self) -> bool {
        matches!(self.state, State::Done)
    }

    /// Decompresses until there are `length` bytes of output.
    pub fn run(&mut self, length: usize) -> Stop {
        self.start = self.output.len();
        loop {
            let start = self.position;
            if let Err(stop) = self.step(length) {
                if stop == Stop::Input {
                    // This step begins again with more input
                    self.position = start;
                    self.is_empty = true;
                }
                return stop;
            }
        }
    }

    fn step(&mut self, length: usize) -> Result {
        let left = length.saturating_sub(self.output.len());
        self.state = match self.state {
            State::Header => self.header()?,
            State::Block if self.is_last_block => State::Checksum,
            State::Block => self.block()?,
            State::Stored(0) => State::Block,
            State::Stored(length) => {
                let from = self.position / 8;
                let count = length.min(left).min(self.input.len() - from);
                if count == 0 {
                    return Err(if left == 0 { Stop::Output } else { Stop::Input });
                }
                self.output.extend(&self.input[from..from + count]);
                self.position += count * 8;
                State::Stored(length - count)
            }
            State::Code => self.code()?,
            State::Literal(_) | State::Match { .. } if left == 0 => return Err(Stop::Output),
            State::Literal(byte) => {
                self.output.push(byte);
                State::Code
            }
            State::Match { length, distance } => {
                // Sic: in one call more is possible than the window has
                let new = self.output.len() - self.start;
                if distance > new + self.start.min(self.window) {
                    return Err(Stop::Damaged("invalid distance too far back"));
                }
                let count = length.min(left);
                for _ in 0..count {
                    self.output.push(self.output[self.output.len() - distance]);
                }
                match length - count {
                    0 => State::Code,
                    length => State::Match { length, distance },
                }
            }
            State::Checksum => {
                self.position = self.position.next_multiple_of(8);
                let sum = (self.bits(32)? as u32).swap_bytes();
                if sum != adler32(&self.output) {
                    return Err(Stop::Damaged("incorrect data check"));
                }
                State::Done
            }
            State::Done => return Err(Stop::End),
        };
        Ok(())
    }

    fn header(&mut self) -> Result<State> {
        let size = self.bits(8)? >> 4;
        if size > 7 {
            return Err(Stop::Damaged("invalid window size (libpng)"));
        }
        self.position -= 8;
        let header = self.bits(16)?;
        if ((header & 0xff) << 8 | header >> 8) % 31 != 0 {
            return Err(Stop::Damaged("incorrect header check"));
        }
        if header & 0xf != 8 {
            return Err(Stop::Damaged("unknown compression method"));
        }
        if header & 0x2000 != 0 {
            self.bits(32)?;
            return Err(Stop::Damaged("missing LZ dictionary"));
        }
        self.window = 1 << (size + 8);
        Ok(State::Block)
    }

    fn block(&mut self) -> Result<State> {
        let is_last = self.bits(1)? == 1;
        let state = match self.bits(2)? {
            0 => {
                self.position = self.position.next_multiple_of(8);
                let (length, inverted) = (self.bits(16)?, self.bits(16)?);
                if length != inverted ^ 0xffff {
                    return Err(Stop::Damaged("invalid stored block lengths"));
                }
                State::Stored(length)
            }
            1 => {
                let mut lengths = [8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                (self.codes, _) = Codes::new(&lengths);
                (self.distance_codes, _) = Codes::new(&[5; 32]);
                State::Code
            }
            2 => self.dynamic_codes()?,
            _ => return Err(Stop::Damaged("invalid block type")),
        };
        self.is_last_block = is_last;
        Ok(state)
    }

    fn dynamic_codes(&mut self) -> Result<State> {
        const ORDER: [usize; 19] = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        let counts = self.bits(14)?;
        let count = 257 + (counts & 31);
        let distance_count = 1 + (counts >> 5 & 31);
        if count > 286 || distance_count > 30 {
            return Err(Stop::Damaged("too many length or distance symbols"));
        }
        let mut lengths = [0; 19];
        for symbol in &ORDER[..4 + (counts >> 10)] {
            lengths[*symbol] = self.bits(3)? as u8;
        }
        let (codes, unused) = Codes::new(&lengths);
        if unused != 0 {
            return Err(Stop::Damaged("invalid code lengths set"));
        }

        let mut lengths = Vec::new();
        while lengths.len() < count + distance_count {
            // Sic: without any code the symbol is 0
            let symbol = match codes.longest {
                0 => self.bits(1).map(|_| 0)?,
                _ => self.symbol(&codes)?.unwrap_or(0),
            };
            let (length, repeat) = match symbol {
                0..=15 => (symbol as u8, 1),
                16 => {
                    let repeat = 3 + self.bits(2)?;
                    let last = lengths.last().copied();
                    let last = last.ok_or(Stop::Damaged("invalid bit length repeat"))?;
                    (last, repeat)
                }
                17 => (0, 3 + self.bits(3)?),
                _ => (0, 11 + self.bits(7)?),
            };
            if lengths.len() + repeat > count + distance_count {
                return Err(Stop::Damaged("invalid bit length repeat"));
            }
            lengths.resize(lengths.len() + repeat, length);
        }
        if lengths[256] == 0 {
            return Err(Stop::Damaged("invalid code -- missing end-of-block"));
        }
        // A single code may be shorter than necessary
        let is_valid = |codes: &Codes, unused| unused == 0 || (unused > 0 && codes.longest == 1);
        let (codes, unused) = Codes::new(&lengths[..count]);
        if !is_valid(&codes, unused) {
            return Err(Stop::Damaged("invalid literal/lengths set"));
        }
        let (distance_codes, unused) = Codes::new(&lengths[count..]);
        if !is_valid(&distance_codes, unused) {
            return Err(Stop::Damaged("invalid distances set"));
        }
        (self.codes, self.distance_codes) = (codes, distance_codes);
        Ok(State::Code)
    }

    /// A byte, a distance or the end of a block.
    fn code(&mut self) -> Result<State> {
        const INVALID: Stop = Stop::Damaged("invalid literal/length code");
        const INVALID_DISTANCE: Stop = Stop::Damaged("invalid distance code");
        let symbol = Self::next_symbol(&self.codes, &self.input, &mut self.position)?;
        let length = match symbol.ok_or(INVALID)? {
            byte @ 0..=255 => return Ok(State::Literal(byte as u8)),
            256 => return Ok(State::Block),
            symbol @ 257..=264 => symbol - 254,
            285 => 258,
            symbol @ 265..=284 => {
                let extra = (symbol - 261) / 4;
                ((4 + (symbol - 261) % 4) << extra) + 3 + self.bits(extra)?
            }
            _ => return Err(INVALID),
        };
        let symbol = Self::next_symbol(&self.distance_codes, &self.input, &mut self.position)?;
        let distance = match symbol.ok_or(INVALID_DISTANCE)? {
            symbol @ 0..=3 => symbol + 1,
            symbol @ 4..=29 => {
                let extra = symbol / 2 - 1;
                ((2 + symbol % 2) << extra) + 1 + self.bits(extra)?
            }
            _ => return Err(INVALID_DISTANCE),
        };
        Ok(State::Match { length, distance })
    }

    fn symbol(&mut self, codes: &Codes) -> Result<Option<usize>> {
        Self::next_symbol(codes, &self.input, &mut self.position)
    }

    /// `None` when no symbol has this code.
    fn next_symbol(codes: &Codes, input: &[u8], position: &mut usize) -> Result<Option<usize>> {
        let (mut code, mut first, mut index) = (0, 0, 0);
        for count in &codes.counts[1..=codes.longest.max(1)] {
            let byte = input.get(*position / 8).ok_or(Stop::Input)?;
            code |= (byte >> (*position % 8) & 1) as usize;
            *position += 1;
            if code < first + count {
                return Ok(Some(codes.symbols[index + code - first] as usize));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Ok(None)
    }

    fn bits(&mut self, count: usize) -> Result<usize> {
        let end = self.position + count;
        if end > self.input.len() * 8 {
            return Err(Stop::Input);
        }
        let bytes = &self.input[self.position / 8..end.div_ceil(8)];
        let number = bytes
            .iter()
            .rev()
            .fold(0, |number, byte| number << 8 | *byte as u64);
        let bits = number >> (self.position % 8) & ((1 << count) - 1);
        self.position = end;
        Ok(bits as usize)
    }
}

/// Huffman codes.
#[derive(Default)]
struct Codes {
    /// Number of codes with a length
    counts: [usize; MAX_BITS + 1],
    /// In the order of the codes
    symbols: Vec<u16>,
    /// 0 if there are no codes
    longest: usize,
}

impl Codes {
    /// Also returns how many codes are not used: 0 for no codes at all, below 0 when there are
    /// too many.
    fn new(lengths: &[u8]) -> (Self, i32) {
        let mut counts = [0; MAX_BITS + 1];
        for length in lengths {
            counts[*length as usize] += 1;
        }
        counts[0] = 0;
        let longest = counts.iter().rposition(|count| *count > 0).unwrap_or(0);
        let mut unused = 1;
        for count in &counts[1..] {
            unused = unused * 2 - *count as i32;
            if unused < 0 {
                break;
            }
        }
        let symbols = (1..=MAX_BITS as u8).flat_map(|length| {
            let symbols = (0..).zip(lengths);
            symbols.filter_map(move |(symbol, other)| (*other == length).then_some(symbol))
        });
        let codes = Self {
            symbols: symbols.collect(),
            longest,
            counts,
        };
        (codes, if longest == 0 { 0 } else { unused })
    }
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1, 0);
    // The sums fit into 32 bits for this many bytes
    for bytes in bytes.chunks(5552) {
        for byte in bytes {
            a += *byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use super::super::image::files;
    use super::*;
    use crate::engine::rand::Rand;

    #[test]
    fn pieces_of_input_and_output() {
        let mut rand = Rand::default();
        for size in [0, 1, 300, 70_000] {
            // Few different bytes in rows, so that there are all kinds of codes
            let mut bytes = Vec::new();
            while bytes.len() < size {
                let length = rand.number(1, 300) as usize;
                bytes.resize(bytes.len() + length, rand.number(0, 40) as u8);
            }
            bytes.truncate(size);
            let compressed = files::deflate(&bytes);
            let mut input = compressed.chunks(7);
            let mut inflater = Inflater::default();
            let mut length = 0;
            loop {
                match inflater.run(length) {
                    Stop::Input => inflater.add_input(input.next().unwrap()),
                    Stop::Output => length += 100,
                    Stop::End => break,
                    Stop::Damaged(message) => panic!("{message}"),
                }
            }
            assert!(inflater.is_done() && inflater.output == bytes);
        }
    }

    #[test]
    fn damaged_data() {
        let run = |bytes: &[u8]| {
            let mut inflater = Inflater::default();
            inflater.add_input(bytes);
            inflater.run(1000)
        };
        let good = files::deflate(&[1, 2, 3]);
        assert_eq!(run(&good), Stop::End);
        let mut wrong = good.clone();
        *wrong.last_mut().unwrap() ^= 1;
        assert_eq!(run(&wrong), Stop::Damaged("incorrect data check"));
        assert_eq!(run(&[0x78, 0]), Stop::Damaged("incorrect header check"));
        assert_eq!(run(&good[..good.len() - 1]), Stop::Input);
    }
}
