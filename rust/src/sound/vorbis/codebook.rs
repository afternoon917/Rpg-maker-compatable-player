//! Codes of different length for numbers and for groups of numbers.
//!
//! After `codebook.c` and `sharedbook.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD
//! licence.

use super::bits::{Bits, digits};

/// Most numbers in all codebooks of a file together. Real files have some thousands, but a few
/// bytes are enough to ask for millions.
pub const MOST_VALUES: u32 = 1 << 21;

/// A codebook as it is in the file: `static_codebook`
pub struct Codebook {
    pub dimensions: u32,
    pub entries: u32,
    /// Digits of the code of each entry, 0 if it has none
    sizes: Vec<u8>,
    vectors: Option<Vectors>,
}

/// The numbers that the entries stand for
struct Vectors {
    are_lattice: bool,
    /// Each number is counted from the one before.
    are_differences: bool,
    smallest: f32,
    step: f32,
    values: Vec<u16>,
}

impl Codebook {
    /// `vorbis_staticbook_unpack`. `room` is how many values there may still be.
    pub fn read(bits: &mut Bits, room: &mut u32) -> Option<Self> {
        if bits.read(24)? != 0x56_43_42 {
            return None;
        }
        let (dimensions, entries) = (bits.read(16)?, bits.read(24)?);
        if digits(dimensions) + digits(entries) > 24 {
            return None;
        }
        // The original has no such limit.
        *room = room.checked_sub(entries)?;
        let sizes = read_sizes(bits, entries)?;
        let vectors = match bits.read(4)? {
            0 => None,
            kind @ 1..=2 => {
                *room = room.checked_sub(entries * dimensions)?;
                let count = if kind == 1 {
                    lattice_size(entries, dimensions)
                } else {
                    entries * dimensions
                };
                Some(Vectors::read(bits, kind == 1, count)?)
            }
            _ => return None,
        };
        Some(Self {
            dimensions,
            entries,
            sizes,
            vectors,
        })
    }

    pub fn has_vectors(&self) -> bool {
        self.vectors.is_some()
    }

    /// Whether each row of bits begins with the code of one entry, and only one: what
    /// `_make_words` checks. A single code of one digit is allowed too.
    pub fn is_complete(&self) -> bool {
        const ALL: u64 = 1 << 32;
        let used = || self.sizes.iter().filter(|&&size| size > 0);
        // Codes of 32 digits that begin with one of them
        let share = used().map(|size| ALL >> size).sum::<u64>();
        match used().count() {
            0 => true,
            1 => share == ALL / 2,
            _ => share == ALL,
        }
    }

    /// `vorbis_book_init_decode`, for a codebook that is complete
    pub fn table(&self) -> CodeTable {
        const MOST_STARTS: u32 = 8;
        let mut codes = self.codes();
        if codes.is_empty() {
            return CodeTable {
                dimensions: self.dimensions as usize,
                ..CodeTable::default()
            };
        }
        codes.sort_unstable();
        let digits = (digits(codes.len() as u32).max(9) - 4).min(MOST_STARTS);
        let starts = (0..1u32 << digits).map(|start| {
            let first = start.reverse_bits();
            let last = first | u32::MAX >> digits;
            let up_to = |code: u32| codes.partition_point(|entry| entry.0 <= code) as u32;
            (up_to(first).saturating_sub(1), up_to(last))
        });
        CodeTable {
            dimensions: self.dimensions as usize,
            starts: starts.collect(),
            sizes: codes.iter().map(|&(_, entry)| self.sizes[entry]).collect(),
            vectors: codes
                .iter()
                .flat_map(|&(_, entry)| self.vector(entry))
                .collect(),
            entries: codes.iter().map(|&(_, entry)| entry as u32).collect(),
            codes: codes.into_iter().map(|(code, _)| code).collect(),
        }
    }

    /// The code of each entry that has one: always the lowest that is still free. They begin at
    /// the highest digit.
    fn codes(&self) -> Vec<(u32, usize)> {
        // For each number of digits a start that no code has yet. There is never more than one.
        let mut free = [None; 33];
        free[0] = Some(0);
        let mut codes = Vec::new();
        for (entry, &size) in self.sizes.iter().enumerate().filter(|(_, size)| **size > 0) {
            let size = usize::from(size);
            let nearest = (0..=size)
                .rev()
                .find_map(|digits| Some((digits, free[digits]?)));
            let Some((digits, code)) = nearest else {
                break;
            };
            free[digits] = None;
            for (digits, start) in free.iter_mut().enumerate().take(size + 1).skip(digits + 1) {
                *start = Some(code | 1 << (32 - digits));
            }
            codes.push((code, entry));
        }
        codes
    }

    /// `_book_unquantize`
    fn vector(&self, entry: usize) -> impl Iterator<Item = f32> {
        let dimensions = self.dimensions as usize;
        let vectors = self.vectors.iter();
        vectors.flat_map(move |vectors| {
            let mut last = 0.0;
            let mut rest = entry;
            (0..dimensions).map(move |dimension| {
                let index = if vectors.are_lattice {
                    let index = rest % vectors.values.len();
                    rest /= vectors.values.len();
                    index
                } else {
                    entry * dimensions + dimension
                };
                let value = f64::from(vectors.values[index]) * f64::from(vectors.step);
                let value = (value + f64::from(vectors.smallest) + f64::from(last)) as f32;
                if vectors.are_differences {
                    last = value;
                }
                value
            })
        })
    }
}

impl Vectors {
    fn read(bits: &mut Bits, are_lattice: bool, count: u32) -> Option<Self> {
        let (smallest, step) = (read_float(bits)?, read_float(bits)?);
        let size = bits.read(4)? + 1;
        let are_differences = bits.is_set()?;
        if u64::from(count) * u64::from(size) > bits.rest() {
            return None;
        }
        let values = (0..count).map(|_| bits.read(size).map(|value| value as u16));
        Some(Self {
            are_lattice,
            are_differences,
            smallest,
            step,
            values: values.collect::<Option<_>>()?,
        })
    }
}

fn read_sizes(bits: &mut Bits, entries: u32) -> Option<Vec<u8>> {
    let mut sizes = Vec::new();
    if bits.is_set()? {
        // How many have one digit, two digits...
        let mut size = bits.read(5)? + 1;
        while (sizes.len() as u32) < entries {
            let rest = entries - sizes.len() as u32;
            let count = bits.read(digits(rest))?;
            let is_too_much = count > 0 && (count - 1) >> (size - 1).min(31) > 1;
            if size > 32 || count > rest || is_too_much {
                return None;
            }
            sizes.resize(sizes.len() + count as usize, size as u8);
            size += 1;
        }
    } else {
        let has_gaps = bits.is_set()?;
        let least = if has_gaps { 1 } else { 5 };
        if u64::from(entries) * least > bits.rest() {
            return None;
        }
        for _ in 0..entries {
            let has_code = !has_gaps || bits.is_set()?;
            sizes.push(if has_code { bits.read(5)? as u8 + 1 } else { 0 });
        }
    }
    Some(sizes)
}

/// `_float32_unpack`: a sign, an exponent of 10 bits and 21 digits
fn read_float(bits: &mut Bits) -> Option<f32> {
    let number = bits.read(32)?;
    let digits = f64::from(number & 0x1f_ffff);
    let exponent = (number >> 21 & 0x3ff) as i32 - 20 - 768;
    let size = digits * 2f64.powi(exponent.clamp(-63, 63));
    Some(if number >> 31 == 1 { -size } else { size } as f32)
}

/// `_book_maptype1_quantvals`: the largest number that is not more than `entries` when it is
/// multiplied with itself `dimensions` times
fn lattice_size(entries: u32, dimensions: u32) -> u32 {
    if dimensions == 0 {
        return 0;
    }
    let (mut size, mut too_large) = (0, u64::from(entries) + 1);
    while too_large - size > 1 {
        let middle = size.midpoint(too_large);
        match middle.checked_pow(dimensions) {
            Some(power) if power <= entries.into() => size = middle,
            _ => too_large = middle,
        }
    }
    size as u32
}

/// A codebook that is ready for use: `codebook`. The entries are sorted by their codes.
///
/// The default one has no entry. It stands for damaged codebooks.
#[derive(Default)]
pub struct CodeTable {
    dimensions: usize,
    /// Which entries can be meant when the next bits are known: the first one and where they end
    starts: Vec<(u32, u32)>,
    /// They begin at the highest digit.
    codes: Vec<u32>,
    sizes: Vec<u8>,
    /// Their places in the file
    entries: Vec<u32>,
    vectors: Vec<f32>,
}

impl CodeTable {
    pub fn is_empty(&self) -> bool {
        self.codes.is_empty()
    }

    pub fn dimensions(&self) -> usize {
        self.dimensions
    }

    /// `vorbis_book_decode`
    pub fn read(&self, bits: &mut Bits) -> Option<u32> {
        self.find(bits).map(|index| self.entries[index])
    }

    /// `decode_packed_entry_number`. If the packet ends before the code does, then nothing can be
    /// read any more.
    #[inline]
    fn find(&self, bits: &mut Bits) -> Option<usize> {
        let next = bits.peek();
        let start = next as usize & self.starts.len().wrapping_sub(1);
        let &(first, end) = self.starts.get(start)?;
        let (first, end) = (first as usize, end as usize);
        let index = if end - first > 1 {
            let code = next.reverse_bits();
            first + self.codes[first + 1..end].partition_point(|&other| other <= code)
        } else {
            first
        };
        bits.skip(self.sizes[index].into())?;
        Some(index)
    }

    #[inline]
    pub fn read_vector(&self, bits: &mut Bits) -> Option<&[f32]> {
        let start = self.find(bits)? * self.dimensions;
        self.vectors.get(start..start + self.dimensions)
    }

    /// `vorbis_book_decodev_add`: fills `sums` with vectors, one behind the other.
    #[inline]
    pub fn add_vectors(&self, bits: &mut Bits, sums: &mut [f32]) -> Option<()> {
        match self.dimensions {
            _ if self.is_empty() || sums.is_empty() => Some(()),
            0 => {
                while self.find(bits).is_some() {}
                None
            }
            2 => self.add_small_vectors::<2>(bits, sums),
            4 => self.add_small_vectors::<4>(bits, sums),
            8 => self.add_small_vectors::<8>(bits, sums),
            dimensions => {
                for sums in sums.chunks_mut(dimensions) {
                    add(sums, self.read_vector(bits)?);
                }
                Some(())
            }
        }
    }

    /// The same, but the compiler knows the size.
    fn add_small_vectors<const N: usize>(&self, bits: &mut Bits, sums: &mut [f32]) -> Option<()> {
        let vectors = self.vectors.as_chunks::<N>().0;
        let (parts, rest) = sums.as_chunks_mut::<N>();
        for part in parts {
            let vector = vectors.get(self.find(bits)?)?;
            for (sum, value) in part.iter_mut().zip(vector) {
                *sum += value;
            }
        }
        if !rest.is_empty() {
            add(rest, self.read_vector(bits)?);
        }
        Some(())
    }

    /// `vorbis_book_decodevs_add`: the first numbers of all vectors, then the second ones...
    /// Nothing is added if the packet ends in it.
    pub fn add_spread_vectors(&self, bits: &mut Bits, sums: &mut [f32]) -> Option<()> {
        if self.is_empty() {
            return Some(());
        }
        // The original divides by 0 too, which is a crash there.
        let count = sums.len().checked_div(self.dimensions)?;
        let mut ahead = bits.clone();
        if (0..count).any(|_| self.find(&mut ahead).is_none()) {
            *bits = ahead;
            return None;
        }
        for index in 0..count {
            let vector = self.read_vector(bits)?;
            for (sum, value) in sums[index..].iter_mut().step_by(count).zip(vector) {
                *sum += value;
            }
        }
        Some(())
    }
}

fn add(sums: &mut [f32], values: &[f32]) {
    for (sum, value) in sums.iter_mut().zip(values) {
        *sum += value;
    }
}

#[cfg(test)]
mod tests {
    use super::super::bits::tests::Writer;
    use super::*;

    fn book(sizes: &[u8]) -> Codebook {
        Codebook {
            dimensions: 1,
            entries: sizes.len() as u32,
            sizes: sizes.to_vec(),
            vectors: None,
        }
    }

    #[test]
    fn codes_have_to_be_complete() {
        let cases: [(&[u8], bool); 6] = [
            (&[0, 0], true),
            (&[0, 1], true),
            (&[2], false),
            (&[3, 1, 0, 3, 2], true),
            (&[1, 2], false),
            (&[1, 2, 2, 32], false),
        ];
        for (sizes, is_complete) in cases {
            assert_eq!(book(sizes).is_complete(), is_complete, "{sizes:?}");
        }
    }

    /// The example of the Vorbis specification
    #[test]
    fn lowest_free_code_is_given() {
        let book = book(&[2, 4, 4, 4, 4, 2, 3, 3]);
        let codes = book.codes().into_iter().map(|(code, _)| code >> 28);
        let expected = [
            0b0000, 0b0100, 0b0101, 0b0110, 0b0111, 0b1000, 0b1100, 0b1110,
        ];
        assert!(codes.eq(expected));

        let table = book.table();
        let mut writer = Writer::default();
        // The codes 111, 0111, 10 and 0100
        writer
            .put(0b111, 3)
            .put(0b1110, 4)
            .put(0b01, 2)
            .put(0b0010, 4);
        let mut bits = Bits::new(&writer.bytes);
        let entries = [(); 4].map(|_| table.read(&mut bits));
        assert_eq!(entries, [Some(7), Some(4), Some(5), Some(1)]);
        let mut bits = Bits::new(&[0b1010_1000]);
        bits.skip(5);
        assert_eq!((table.read(&mut bits), bits.rest()), (Some(5), 1));
        assert_eq!((table.read(&mut bits), bits.rest()), (None, 0));
    }

    #[test]
    fn long_codes_are_found() {
        // One of each length up to 31 and two of 32
        let sizes = (1..=32).chain([32]).collect::<Vec<_>>();
        let table = book(&sizes).table();
        for entry in 0..33 {
            let mut writer = Writer::default();
            writer.put(u32::MAX, entry.min(32)).put(0, 32);
            assert_eq!(table.read(&mut Bits::new(&writer.bytes)), Some(entry));
        }
        assert_eq!(book(&[1]).table().read(&mut Bits::new(&[1])), Some(0));
        assert_eq!(CodeTable::default().read(&mut Bits::new(&[1])), None);
    }

    /// Two dimensions with the values -1, 0.5 and 2
    fn lattice(are_differences: bool) -> CodeTable {
        let vectors = Vectors {
            are_lattice: true,
            are_differences,
            smallest: -1.0,
            step: 1.5,
            values: vec![0, 1, 2],
        };
        let book = Codebook {
            dimensions: 2,
            vectors: Some(vectors),
            ..book(&[3, 3, 3, 3, 3, 3, 3, 0, 3])
        };
        assert!(book.is_complete());
        book.table()
    }

    #[test]
    fn vectors_are_added() {
        let mut writer = Writer::default();
        writer.put(0b100, 3).put(0b111, 3).put(0b110, 3);
        let read = |table: &CodeTable, count, are_spread| {
            let mut sums = vec![10.0; count];
            let mut bits = Bits::new(&writer.bytes[..count.div_ceil(4)]);
            let result = if are_spread {
                table.add_spread_vectors(&mut bits, &mut sums)
            } else {
                table.add_vectors(&mut bits, &mut sums)
            };
            (result, sums)
        };
        let table = lattice(false);
        assert_eq!(
            read(&table, 4, false),
            (Some(()), vec![10.5, 9.0, 12.0, 12.0])
        );
        assert_eq!(read(&table, 5, false).1, [10.5, 9.0, 12.0, 12.0, 9.0]);
        assert_eq!(
            read(&table, 4, true),
            (Some(()), vec![10.5, 12.0, 9.0, 12.0])
        );
        // A vector is missing.
        assert_eq!(read(&table, 0, true), (Some(()), vec![]));
        let mut sums = [0.0; 6];
        let mut bits = Bits::new(&writer.bytes[..1]);
        assert_eq!(table.add_spread_vectors(&mut bits, &mut sums), None);
        assert_eq!((sums, bits.rest()), ([0.0; 6], 0));
        let mut bits = Bits::new(&writer.bytes[..1]);
        assert_eq!(table.add_vectors(&mut bits, &mut sums), None);
        assert_eq!(sums, [0.5, -1.0, 2.0, 2.0, 0.0, 0.0]);

        assert_eq!(read(&lattice(true), 2, false).1, [10.5, 9.5]);
    }

    #[test]
    fn lattice_is_as_large_as_possible() {
        let cases = [(81, 4, 3), (80, 4, 2), (125, 3, 5), (0, 2, 0), (5, 1, 5)];
        for (entries, dimensions, size) in cases {
            assert_eq!(lattice_size(entries, dimensions), size);
        }
        assert_eq!(lattice_size(1, 65535), 1);
        assert_eq!(lattice_size(9, 0), 0);
    }

    #[test]
    fn floats_have_their_own_format() {
        let mut writer = Writer::default();
        writer
            .put(0x5ff0_0000, 32)
            .put(0xdff0_0001, 32)
            .put(u32::MAX, 32);
        let mut bits = Bits::new(&writer.bytes);
        let numbers = [(); 3].map(|_| read_float(&mut bits).unwrap());
        assert_eq!(numbers[0], 0.5);
        assert_eq!(numbers[1], -0.500_000_5);
        assert_eq!(numbers[2], -2097151.0 * 2f32.powi(63));
    }

    /// Few bits are enough to ask for much memory.
    #[test]
    fn too_many_entries_are_refused() {
        for (entries, is_fine) in [(1 << 20, true), (MOST_VALUES + 1, false)] {
            let mut writer = Writer::default();
            writer.put(0x56_43_42, 24).put(1, 16).put(entries, 24);
            writer
                .put(1, 1)
                .put(20, 5)
                .put(entries, digits(entries))
                .put(0, 4);
            let book = Codebook::read(&mut Bits::new(&writer.bytes), &mut MOST_VALUES.clone());
            assert_eq!(book.is_some(), is_fine);
        }
    }
}
