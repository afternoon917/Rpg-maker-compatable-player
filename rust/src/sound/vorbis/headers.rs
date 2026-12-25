//! The three packets at the start of a Vorbis stream.
//!
//! After `info.c` and `mapping0.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD licence.

use super::bits::{Bits, digits};
use super::codebook::{Codebook, MOST_VALUES};
use super::floor::Floor;
use super::residue::Residue;
use crate::sound::Format;
use crate::sound::ogg::loops::LoopTags;

/// The first header
pub struct Identification {
    format: Format,
    /// Of a short and of a long block
    block_sizes: [u16; 2],
}

impl Identification {
    /// `vorbis_synthesis_idheader`: whether this is the first header at all
    pub fn is_start(packet: &[u8]) -> bool {
        packet.starts_with(b"\x01vorbis")
    }

    /// `_vorbis_unpack_info`
    pub fn read(packet: &[u8]) -> Option<Self> {
        let mut bits = Bits::new(packet.strip_prefix(b"\x01vorbis")?);
        let (version, channels, rate) = (bits.read(32)?, bits.read(8)?, bits.read(32)?);
        // Hints about the size of the file
        bits.skip(3 * 32)?;
        let block_sizes = [1 << bits.read(4)?, 1 << bits.read(4)?];
        let is_fine = version == 0
            && channels > 0
            // The original reads a rate above that only on systems with 64 bits, where it goes on
            // with a negative number.
            && (1..=i32::MAX as u32).contains(&rate)
            && 64 <= block_sizes[0]
            && block_sizes[0] <= block_sizes[1]
            && block_sizes[1] <= 8192
            && bits.is_set()?;
        let format = Format {
            rate,
            channels: channels as usize,
        };
        is_fine.then_some(Self {
            format,
            block_sizes,
        })
    }
}

/// `_vorbis_unpack_comment`
pub fn read_comments(packet: &[u8]) -> Option<LoopTags> {
    let (tags, rest) = LoopTags::read(packet.strip_prefix(b"\x03vorbis")?)?;
    (rest.first()? & 1 == 1).then_some(tags)
}

/// Everything that is known before the first block
pub struct Headers {
    pub format: Format,
    pub block_sizes: [u16; 2],
    pub tags: LoopTags,
    /// Sizes of the blocks with each mode
    modes: Vec<u16>,
    /// False if a codebook has no use for a part of its codes, or not enough of them
    pub has_good_codebooks: bool,
    /// The third header. What it says needs much more memory, so it is read again when the
    /// stream is played: a file can have many of them.
    setup: Box<[u8]>,
}

impl Headers {
    pub fn new(first: &Identification, tags: LoopTags, setup: &[u8]) -> Option<Self> {
        let parts = Setup::read(setup, first.format.channels)?;
        let modes = parts.modes.iter();
        let modes = modes.map(|mode| first.block_sizes[usize::from(mode.is_long)]);
        Some(Self {
            format: first.format,
            block_sizes: first.block_sizes,
            tags,
            modes: modes.collect(),
            has_good_codebooks: parts.books.iter().all(Codebook::is_complete),
            setup: setup.into(),
        })
    }

    pub fn setup(&self) -> Option<Setup> {
        Setup::read(&self.setup, self.format.channels)
    }

    /// `vorbis_packet_blocksize`, `None` if the packet is no block of sound
    pub fn block_size(&self, packet: &[u8]) -> Option<u16> {
        let mut bits = Bits::new(packet);
        if bits.is_set()? {
            return None;
        }
        let mode = bits.read(digits(self.modes.len() as u32 - 1))?;
        self.modes.get(mode as usize).copied()
    }
}

/// The third header
pub struct Setup {
    pub books: Vec<Codebook>,
    pub floors: Vec<Floor>,
    pub residues: Vec<Residue>,
    pub mappings: Vec<Mapping>,
    /// At least one
    pub modes: Vec<Mode>,
}

/// Which floor and which residue the channels have
pub struct Mapping {
    pub parts: Vec<MappingPart>,
    /// For each channel
    pub parts_of_channels: Vec<usize>,
    /// Channels that are saved together
    pub pairs: Vec<[usize; 2]>,
}

pub struct MappingPart {
    pub floor: usize,
    pub residue: usize,
}

/// Each block says which mode it has.
pub struct Mode {
    pub is_long: bool,
    pub mapping: usize,
}

impl Setup {
    /// `_vorbis_unpack_books`
    fn read(packet: &[u8], channels: usize) -> Option<Self> {
        let bits = &mut Bits::new(packet.strip_prefix(b"\x05vorbis")?);
        let mut room = MOST_VALUES;
        let books = read_list(bits, 8, |bits| Codebook::read(bits, &mut room))?;
        // Not used by the format
        read_list(bits, 6, |bits| bits.index(16, 1))?;
        let floors = read_list(bits, 6, |bits| Floor::read(bits, &books))?;
        let residues = read_list(bits, 6, |bits| Residue::read(bits, &books))?;
        let mappings = read_list(bits, 6, |bits| {
            Mapping::read(bits, channels, floors.len(), residues.len())
        })?;
        let modes = read_list(bits, 6, |bits| {
            let is_long = bits.is_set()?;
            // Kinds of the window and of the transformation
            bits.index(16, 1)?;
            bits.index(16, 1)?;
            let mapping = bits.index(8, mappings.len())?;
            Some(Mode { is_long, mapping })
        })?;
        bits.is_set()?.then_some(Self {
            books,
            floors,
            residues,
            mappings,
            modes,
        })
    }
}

/// Reads the count of some things, in a number of `digits`, and the things. There is always one.
fn read_list<T>(
    bits: &mut Bits,
    digits: u32,
    mut read: impl FnMut(&mut Bits) -> Option<T>,
) -> Option<Vec<T>> {
    (0..=bits.read(digits)?).map(|_| read(bits)).collect()
}

impl Mapping {
    /// `mapping0_unpack`
    fn read(bits: &mut Bits, channels: usize, floors: usize, residues: usize) -> Option<Self> {
        bits.index(16, 1)?;
        let part_count = if bits.is_set()? { bits.read(4)? + 1 } else { 1 };
        let mut pairs = Vec::new();
        if bits.is_set()? {
            let digits = digits(channels as u32 - 1);
            for _ in 0..=bits.read(8)? {
                let pair = [bits.index(digits, channels)?, bits.index(digits, channels)?];
                if pair[0] == pair[1] {
                    return None;
                }
                pairs.push(pair);
            }
        }
        bits.index(2, 1)?;
        let mut parts_of_channels = vec![0; channels];
        if part_count > 1 {
            for part in &mut parts_of_channels {
                *part = bits.index(4, part_count as usize)?;
            }
        }
        let parts = (0..part_count).map(|_| {
            // Not used by the format
            bits.skip(8)?;
            let (floor, residue) = (bits.index(8, floors)?, bits.index(8, residues)?);
            Some(MappingPart { floor, residue })
        });
        Some(Self {
            parts: parts.collect::<Option<_>>()?,
            parts_of_channels,
            pairs,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::bits::tests::Writer;
    use super::*;
    use crate::sound::ogg::loops::tests::list;

    pub fn identification(channels: u8, rate: u32) -> Vec<u8> {
        let mut packet = b"\x01vorbis\0\0\0\0".to_vec();
        packet.push(channels);
        packet.extend(rate.to_le_bytes());
        packet.extend([0; 12]);
        packet.extend([0x86, 1]);
        packet
    }

    pub fn comments(comments: &[&str]) -> Vec<u8> {
        [b"\x03vorbis", &list(comments)[..], &[1]].concat()
    }

    /// The smallest possible: one codebook with two entries, a floor without any points and
    /// a residue without anything, and two modes: short and long blocks.
    pub fn setup() -> Vec<u8> {
        let mut bits = Writer::default();
        bits.put(0, 8).put(0x56_43_42, 24).put(1, 16).put(2, 24);
        bits.put(0, 2).put(0, 5).put(0, 5).put(0, 4);
        bits.put(0, 6).put(0, 16);
        bits.put(0, 6).put(1, 16).put(0, 5).put(0, 2).put(7, 4);
        bits.put(0, 6).put(0, 16).put(0, 24).put(0, 24).put(0, 24);
        bits.put(0, 6).put(0, 8).put(0, 4);
        bits.put(0, 6).put(0, 16).put(0, 4).put(0, 24);
        bits.put(1, 6);
        bits.put(0, 1)
            .put(0, 32)
            .put(0, 8)
            .put(1, 1)
            .put(0, 32)
            .put(0, 8);
        bits.put(1, 1);
        [b"\x05vorbis", &bits.bytes[..]].concat()
    }

    fn headers(setup: &[u8]) -> Option<Headers> {
        let first = Identification::read(&identification(2, 44100)).unwrap();
        let tags = read_comments(&comments(&["A=1"])).unwrap();
        Headers::new(&first, tags, setup)
    }

    #[test]
    fn size_of_a_block_comes_from_its_mode() {
        let headers = headers(&setup()).unwrap();
        assert_eq!((headers.format.rate, headers.format.channels), (44100, 2));
        let sizes = [0b00, 0b10, 0b01].map(|byte| headers.block_size(&[byte]));
        assert_eq!(sizes, [Some(64), Some(256), None]);
        assert_eq!(headers.block_size(&[]), None);
        assert!(headers.has_good_codebooks && headers.setup().is_some());
    }

    #[test]
    fn damaged_headers_are_refused() {
        let setup = setup();
        for size in 0..setup.len() {
            assert!(headers(&setup[..size]).is_none(), "{size}");
        }
        for bit in 0..setup.len() * 8 {
            let mut setup = setup.clone();
            setup[bit / 8] ^= 1 << (bit % 8);
            headers(&setup);
        }
        let mut first = identification(2, 44100);
        assert!(Identification::read(&first[..29]).is_none());
        first[29] = 0xf0;
        assert!(Identification::read(&first).is_none());
        assert!(Identification::read(&identification(0, 44100)).is_none());
        assert!(Identification::read(&identification(1, u32::MAX)).is_none());
    }
}
