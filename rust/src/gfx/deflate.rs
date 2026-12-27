//! Compressing exactly as zlib 1.3 does it with its default level: `deflate_slow` of its
//! `deflate.c` and `trees.c`.
//!
//! The library that this port uses for everything else finds other matches. That is as good,
//! but a changed picture is a part of a saved game, and those have the same bytes as the ones of
//! the original. All input is there from the beginning, which leaves out most of zlib.

/// The largest distance is this minus [`MIN_LOOKAHEAD`].
const WINDOW: usize = 32768;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MIN_LOOKAHEAD: usize = MAX_MATCH + MIN_MATCH + 1;
const MAX_DISTANCE: usize = WINDOW - MIN_LOOKAHEAD;
/// Matches of 3 bytes are not worth it from this distance on.
const TOO_FAR: usize = 4096;

// The limits of level 6
/// A match of this length makes the search for a better one four times as short.
const GOOD_LENGTH: usize = 8;
/// After a match of this length there is no search for a better one.
const MAX_LAZY: usize = 16;
/// A match of this length ends the search.
const NICE_LENGTH: usize = 128;
const MAX_CHAIN: usize = 128;

/// Symbols in a block
const BLOCK: usize = 16383;

const LITERALS: usize = 256;
const END_BLOCK: usize = 256;
const LENGTH_CODES: usize = 29;
const LITERAL_CODES: usize = LITERALS + 1 + LENGTH_CODES;
const DISTANCE_CODES: usize = 30;
const LENGTHS_CODES: usize = 19;
const HEAP: usize = 2 * LITERAL_CODES + 1;
const MAX_BITS: usize = 15;

const LENGTH_EXTRA: [u8; LENGTH_CODES] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_EXTRA: [u8; DISTANCE_CODES] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const LENGTHS_EXTRA: [u8; LENGTHS_CODES] =
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 3, 7];
/// The order in which the lengths of the codes for lengths are written
const LENGTHS_ORDER: [usize; LENGTHS_CODES] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// `compress`: with the header and the checksum of zlib.
pub fn zlib(bytes: &[u8]) -> Vec<u8> {
    let mut deflate = Deflate::new(bytes);
    deflate.output.bytes.extend([0x78, 0x9c]);
    deflate.run();
    let mut result = deflate.output.bytes;
    result.extend(adler32(bytes).to_be_bytes());
    result
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1_u32, 0_u32);
    // As many as fit into 32 bits
    for bytes in bytes.chunks(5552) {
        for byte in bytes {
            a += u32::from(*byte);
            b += a;
        }
        (a, b) = (a % 65521, b % 65521);
    }
    b << 16 | a
}

/// A byte, or a repetition with its distance
#[derive(Clone, Copy)]
struct Symbol {
    /// 0 for a byte
    distance: u16,
    /// The byte or the length minus 3
    value: u8,
}

struct Deflate<'a> {
    input: &'a [u8],
    output: Bits,
    /// The last place of each hash. 0 is none, so the first byte is never found again.
    head: Vec<usize>,
    /// The place before with the same hash, for the last places
    previous: Vec<usize>,
    symbols: Vec<Symbol>,
    literals: Tree,
    distances: Tree,
    /// First byte of the block
    block_start: usize,
    /// First byte that zlib still has in its memory
    window_start: usize,
}

impl<'a> Deflate<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            output: Bits::default(),
            head: vec![0; WINDOW],
            previous: vec![0; WINDOW],
            symbols: Vec::with_capacity(BLOCK),
            literals: Tree::new(LITERAL_CODES),
            distances: Tree::new(DISTANCE_CODES),
            block_start: 0,
            window_start: 0,
        }
    }

    /// Notes the place of the three bytes at `at` and returns the last place with their hash.
    fn insert(&mut self, at: usize) -> usize {
        let Some(&[a, b, c]) = self.input[at..].first_chunk() else {
            return 0;
        };
        let hash = (usize::from(a) << 10 ^ usize::from(b) << 5 ^ usize::from(c)) % WINDOW;
        let last = std::mem::replace(&mut self.head[hash], at);
        self.previous[at % WINDOW] = last;
        last
    }

    /// `deflate_slow`: a match only counts if there is no longer one at the next byte.
    fn run(&mut self) {
        let mut at = 0;
        let mut window_end = 0;
        let (mut length, mut start) = (MIN_MATCH - 1, 0);
        // The byte before still has to be written
        let mut has_byte = false;
        while at < self.input.len() {
            // `fill_window` with twice the window. It only decides what is still there
            while window_end - at < MIN_LOOKAHEAD {
                if at - self.window_start >= WINDOW + MAX_DISTANCE {
                    self.window_start += WINDOW;
                }
                if window_end == self.input.len() {
                    break;
                }
                window_end = self.input.len().min(self.window_start + 2 * WINDOW);
            }

            let head = self.insert(at);
            let (last_length, last_start) = (length, start);
            length = MIN_MATCH - 1;
            if head != 0 && last_length < MAX_LAZY && at - head <= MAX_DISTANCE {
                (length, start) = self.longest_match(at, head, last_length, start);
                if length == MIN_MATCH && at - start > TOO_FAR {
                    length = MIN_MATCH - 1;
                }
            }
            if last_length >= MIN_MATCH && length <= last_length {
                let is_full = self.tally_match(at - 1 - last_start, last_length);
                let end = at - 1 + last_length;
                for place in at + 1..end {
                    self.insert(place);
                }
                at = end;
                has_byte = false;
                length = MIN_MATCH - 1;
                if is_full {
                    self.flush_block(at, false);
                }
            } else {
                if has_byte && self.tally_byte(self.input[at - 1]) {
                    self.flush_block(at, false);
                }
                has_byte = true;
                at += 1;
            }
        }
        if has_byte {
            self.tally_byte(self.input[at - 1]);
        }
        self.flush_block(at, true);
    }

    /// Length and place of the longest match that is longer than `length`, else `length` and
    /// `start`. The nearest one of the same length.
    fn longest_match(
        &self,
        at: usize,
        head: usize,
        mut length: usize,
        mut start: usize,
    ) -> (usize, usize) {
        let rest = &self.input[at..];
        let rest = &rest[..rest.len().min(MAX_MATCH)];
        let nice_length = NICE_LENGTH.min(rest.len());
        let limit = at.saturating_sub(MAX_DISTANCE);
        let chain = match length >= GOOD_LENGTH {
            true => MAX_CHAIN / 4,
            false => MAX_CHAIN,
        };
        let mut place = head;
        for _ in 0..chain {
            // A quick look at the byte that would make it longer
            if length >= rest.len() || self.input[place + length] == rest[length] {
                let pairs = rest.iter().zip(&self.input[place..]);
                let new = pairs.take_while(|(a, b)| a == b).count();
                if new > length {
                    (length, start) = (new, place);
                    if new >= nice_length {
                        break;
                    }
                }
            }
            place = self.previous[place % WINDOW];
            if place <= limit {
                break;
            }
        }
        (length.min(rest.len()), start)
    }

    /// Whether the block is full.
    fn tally_byte(&mut self, byte: u8) -> bool {
        self.literals.frequency[usize::from(byte)] += 1;
        self.symbols.push(Symbol {
            distance: 0,
            value: byte,
        });
        self.symbols.len() == BLOCK
    }

    fn tally_match(&mut self, distance: usize, length: usize) -> bool {
        let value = (length - MIN_MATCH) as u8;
        self.literals.frequency[LITERALS + 1 + length_code(value).0] += 1;
        self.distances.frequency[distance_code(distance as u16).0] += 1;
        self.symbols.push(Symbol {
            distance: distance as u16,
            value,
        });
        self.symbols.len() == BLOCK
    }

    /// `_tr_flush_block`: the block goes up to `end`. It is written in the shortest of the three
    /// ways.
    fn flush_block(&mut self, end: usize, is_last: bool) {
        self.literals.frequency[END_BLOCK] = 1;
        let mut size = Size::default();
        self.literals.build(
            Some(literal_length),
            &LENGTH_EXTRA,
            LITERALS + 1,
            MAX_BITS,
            &mut size,
        );
        self.distances
            .build(Some(|_| 5), &DISTANCE_EXTRA, 0, MAX_BITS, &mut size);

        let mut lengths = Tree::new(LENGTHS_CODES);
        for tree in [&self.literals, &self.distances] {
            tree.write_lengths(|code, _, _| lengths.frequency[code] += 1);
        }
        lengths.build(None, &LENGTHS_EXTRA, 0, 7, &mut size);
        let count = (4..=LENGTHS_CODES).rev();
        let count = { count }.find(|count| lengths.length[LENGTHS_ORDER[count - 1]] != 0);
        let count = count.unwrap_or(4);
        size.dynamic += 3 * count + 5 + 5 + 4;

        let bytes = |bits: usize| (bits + 3).div_ceil(8);
        let (dynamic, fixed) = (bytes(size.dynamic), bytes(size.fixed));
        let last = u32::from(is_last);
        let output = &mut self.output;
        let is_there = self.block_start >= self.window_start;
        if end - self.block_start + 4 <= dynamic.min(fixed) && is_there {
            output.write(last, 3);
            output.fill_byte();
            let bytes = &self.input[self.block_start..end];
            let length = bytes.len() as u16;
            output.bytes.extend(length.to_le_bytes());
            output.bytes.extend((!length).to_le_bytes());
            output.bytes.extend(bytes);
        } else if fixed <= dynamic {
            output.write(1 << 1 | last, 3);
            let mut literals = Tree::new(LITERAL_CODES + 2);
            let mut distances = Tree::new(DISTANCE_CODES);
            for (code, length) in literals.length.iter_mut().enumerate() {
                *length = literal_length(code);
            }
            distances.length.fill(5);
            literals.make_codes();
            distances.make_codes();
            write_symbols(output, &self.symbols, &literals, &distances);
        } else {
            output.write(2 << 1 | last, 3);
            output.write((self.literals.used - 257) as u32, 5);
            output.write((self.distances.used - 1) as u32, 5);
            output.write((count - 4) as u32, 4);
            for code in &LENGTHS_ORDER[..count] {
                output.write(lengths.length[*code].into(), 3);
            }
            for tree in [&self.literals, &self.distances] {
                tree.write_lengths(|code, extra, bits| {
                    lengths.write(output, code);
                    output.write(extra, bits);
                });
            }
            write_symbols(output, &self.symbols, &self.literals, &self.distances);
        }
        if is_last {
            output.fill_byte();
        }
        self.symbols.clear();
        self.literals.clear();
        self.distances.clear();
        self.block_start = end;
    }
}

/// `compress_block`
fn write_symbols(output: &mut Bits, symbols: &[Symbol], literals: &Tree, distances: &Tree) {
    for symbol in symbols {
        if symbol.distance == 0 {
            literals.write(output, symbol.value.into());
            continue;
        }
        let (code, extra) = length_code(symbol.value);
        literals.write(output, LITERALS + 1 + code);
        output.write(extra, LENGTH_EXTRA[code].into());
        let (code, extra) = distance_code(symbol.distance);
        distances.write(output, code);
        output.write(extra, DISTANCE_EXTRA[code].into());
    }
    literals.write(output, END_BLOCK);
}

/// The code for a length minus 3, and what comes after it
fn length_code(value: u8) -> (usize, u32) {
    let value = u32::from(value);
    match value {
        0..8 => (value as usize, 0),
        255 => (LENGTH_CODES - 1, 0),
        _ => {
            // Four codes for each power of 2
            let bits = value.ilog2() - 2;
            let code = 4 * bits as usize + (value >> bits) as usize;
            (code, value & ((1 << bits) - 1))
        }
    }
}

fn distance_code(distance: u16) -> (usize, u32) {
    let value = u32::from(distance) - 1;
    match value {
        0..4 => (value as usize, 0),
        _ => {
            let bits = value.ilog2() - 1;
            let code = 2 * bits as usize + (value >> bits) as usize;
            (code, value & ((1 << bits) - 1))
        }
    }
}

/// Bits of a code for bytes and lengths in a block with fixed codes
fn literal_length(code: usize) -> u8 {
    match code {
        0..144 => 8,
        144..256 => 9,
        256..280 => 7,
        _ => 8,
    }
}

/// Bits of a block with codes of its own or with the fixed ones
#[derive(Default)]
struct Size {
    dynamic: usize,
    fixed: usize,
}

/// The codes of a block
struct Tree {
    frequency: Vec<u32>,
    length: Vec<u8>,
    code: Vec<u16>,
    /// Number of the last code that is used, plus 1
    used: usize,
}

impl Tree {
    fn new(codes: usize) -> Self {
        Self {
            frequency: vec![0; codes],
            length: vec![0; codes],
            code: vec![0; codes],
            used: codes,
        }
    }

    fn clear(&mut self) {
        self.frequency.fill(0);
    }

    fn write(&self, output: &mut Bits, code: usize) {
        output.write(self.code[code].into(), self.length[code].into());
    }

    /// `build_tree`: which code has how many bits. `fixed` tells it for the fixed codes, codes
    /// from `base` on have `extra` bits after them.
    fn build(
        &mut self,
        fixed: Option<fn(usize) -> u8>,
        extra: &[u8],
        base: usize,
        max_bits: usize,
        size: &mut Size,
    ) {
        let codes = self.frequency.len();
        let mut heap = Heap {
            places: vec![0; HEAP],
            length: 0,
            frequency: self.frequency.clone(),
            depth: vec![0; codes],
        };
        self.used = 0;
        for code in 0..codes {
            if self.frequency[code] != 0 {
                heap.length += 1;
                heap.places[heap.length] = code;
                self.used = code + 1;
            }
        }
        // There are always two codes at least. The size does not count those that were added.
        // Their frequency only matters for the shape of the tree
        let mut added = Vec::new();
        while heap.length < 2 {
            let code = if self.used < 3 { self.used } else { 0 };
            self.used = self.used.max(code + 1);
            heap.length += 1;
            heap.places[heap.length] = code;
            heap.frequency[code] = 1;
            added.push(code);
        }
        for place in (1..=heap.length / 2).rev() {
            heap.move_down(place);
        }

        // The two rarest become one again and again. `order` begins with those at the bottom
        let mut parent = vec![0; HEAP];
        let mut order = Vec::with_capacity(HEAP);
        while heap.length >= 2 {
            let first = heap.places[1];
            heap.places[1] = heap.places[heap.length];
            heap.length -= 1;
            heap.move_down(1);
            let second = heap.places[1];
            order.extend([first, second]);
            let node = heap.frequency.len();
            let sum = heap.frequency[first] + heap.frequency[second];
            heap.frequency.push(sum);
            heap.depth
                .push(heap.depth[first].max(heap.depth[second]) + 1);
            (parent[first], parent[second]) = (node, node);
            heap.places[1] = node;
            heap.move_down(1);
        }

        // `gen_bitlen`: from the top to the bottom
        let mut bits = vec![0; heap.frequency.len()];
        let mut count = [0_usize; MAX_BITS + 1];
        let mut overflow = 0;
        for &node in order.iter().rev() {
            bits[node] = bits[parent[node]] + 1;
            if bits[node] > max_bits {
                bits[node] = max_bits;
                overflow += 1;
            }
            if node < codes {
                count[bits[node]] += 1;
            }
        }
        if overflow > 0 {
            while overflow > 0 {
                let shorter = (1..max_bits).rev().find(|bits| count[*bits] != 0);
                let shorter = shorter.unwrap_or(1);
                count[shorter] -= 1;
                count[shorter + 1] += 2;
                count[max_bits] -= 1;
                overflow -= 2;
            }
            // The rarest ones get the longest codes
            let mut leaves = order.iter().filter(|node| **node < codes);
            for length in (1..=max_bits).rev() {
                for &leaf in leaves.by_ref().take(count[length]) {
                    bits[leaf] = length;
                }
            }
        }
        for code in 0..codes {
            let has_code = heap.frequency[code] != 0;
            self.length[code] = if has_code { bits[code] as u8 } else { 0 };
            if has_code {
                let is_counted = usize::from(!added.contains(&code));
                let after = code.checked_sub(base).map_or(0, |code| extra[code].into());
                let frequency = heap.frequency[code] as usize;
                size.dynamic += frequency * (bits[code] + after);
                size.dynamic -= 1 - is_counted;
                if let Some(fixed) = fixed {
                    let bits = usize::from(fixed(code));
                    size.fixed += frequency * (bits + after);
                    size.fixed -= (1 - is_counted) * bits;
                }
            }
        }
        self.make_codes();
    }

    /// `gen_codes`
    fn make_codes(&mut self) {
        let mut count = [0_u16; MAX_BITS + 1];
        for length in self.length.iter().filter(|length| **length != 0) {
            count[usize::from(*length)] += 1;
        }
        let mut next = [0_u16; MAX_BITS + 1];
        for bits in 1..=MAX_BITS {
            next[bits] = (next[bits - 1] + count[bits - 1]) << 1;
        }
        for (code, length) in self.code.iter_mut().zip(&self.length) {
            if *length != 0 {
                let next = &mut next[usize::from(*length)];
                *code = next.reverse_bits() >> (16 - length);
                *next += 1;
            }
        }
    }

    /// `scan_tree` and `send_tree`: the lengths of all codes as codes for lengths, each with a
    /// number and its bits for how often they repeat.
    fn write_lengths(&self, mut write: impl FnMut(usize, u32, u32)) {
        let lengths = &self.length[..self.used];
        let mut last = None;
        let mut at = 0;
        while at < lengths.len() {
            let length = lengths[at];
            let same = lengths[at..].iter().take_while(|other| **other == length);
            let is_last = last == Some(length);
            let (max, min) = match length {
                0 => (138, 3),
                _ if is_last => (6, 3),
                _ => (7, 4),
            };
            let count = same.take(max).count();
            let repeated = count as u32;
            match length {
                _ if count < min => (0..count).for_each(|_| write(length.into(), 0, 0)),
                0 if count <= 10 => write(17, repeated - 3, 3),
                0 => write(18, repeated - 11, 7),
                _ if is_last => write(16, repeated - 3, 2),
                _ => {
                    write(length.into(), 0, 0);
                    write(16, repeated - 4, 2);
                }
            }
            last = Some(length);
            at += count;
        }
    }
}

/// The nodes of a tree by their frequency, the rarest one at place 1
struct Heap {
    places: Vec<usize>,
    length: usize,
    frequency: Vec<u32>,
    depth: Vec<u8>,
}

impl Heap {
    fn is_smaller(&self, a: usize, b: usize) -> bool {
        let key = |node: usize| (self.frequency[node], self.depth[node]);
        key(a) <= key(b)
    }

    /// `pqdownheap`
    fn move_down(&mut self, mut place: usize) {
        let node = self.places[place];
        let mut below = place * 2;
        while below <= self.length {
            if below < self.length && self.is_smaller(self.places[below + 1], self.places[below]) {
                below += 1;
            }
            if self.is_smaller(node, self.places[below]) {
                break;
            }
            self.places[place] = self.places[below];
            place = below;
            below *= 2;
        }
        self.places[place] = node;
    }
}

/// The compressed bytes. The lowest bit of a number comes first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    rest: u64,
    count: u32,
}

impl Bits {
    fn write(&mut self, value: u32, bits: u32) {
        self.rest |= u64::from(value) << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.bytes.push(self.rest as u8);
            self.rest >>= 8;
            self.count -= 8;
        }
    }

    /// `bi_windup`
    fn fill_byte(&mut self) {
        if self.count > 0 {
            self.bytes.push(self.rest as u8);
        }
        (self.rest, self.count) = (0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::fnv1a;

    fn noise(length: usize, mask: u8) -> Vec<u8> {
        let mut value = 1_u32;
        let bytes = (0..length).map(|_| {
            value = value.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (value >> 16) as u8 & mask
        });
        bytes.collect()
    }

    /// The numbers are the length and the hash of what zlib 1.3 writes.
    #[test]
    fn same_bytes_as_zlib() {
        let image = |at: usize| [1, (at / 640) as u8, (at / 8 % 7) as u8, 0];
        let cases = [
            (vec![], 8, 0x5fe9_5356_c8da_1f85),
            (vec![0; 100_000], 120, 0xffda_8a8e_0707_a2ca),
            // Not compressed, with codes of its own, and from the edge of the window
            (noise(70_000, 0xff), 70_031, 0x33fe_6302_e143_8126),
            (noise(70_000, 3), 20_825, 0xa0dd_41a3_696e_9609),
            (
                (0..60_000).flat_map(image).collect(),
                2_046,
                0x7dd6_605b_57ad_e408,
            ),
            (noise(33_000, 0xff).repeat(3), 99_041, 0x01ff_43d9_8464_d343),
        ];
        for (number, (bytes, length, hash)) in cases.into_iter().enumerate() {
            let compressed = zlib(&bytes);
            let result = (compressed.len(), fnv1a(&compressed));
            assert_eq!(result, (length, hash), "case {number}");
        }
    }
}
