//! From a packet to a block of sound.
//!
//! After `synthesis.c` and `mapping0.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD
//! licence.

use super::bits::{Bits, digits};
use super::codebook::{CodeTable, Codebook};
use super::floor::{Floor, Shape};
use super::headers::{Mapping, Mode, Setup};
use super::mdct::Transform;
use super::residue::{Residue, Work};

pub struct BlockDecoder {
    block_sizes: [u16; 2],
    books: Vec<CodeTable>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<Mode>,
    /// For short and for long blocks
    transforms: [Transform; 2],
    /// For each channel a block, of which the first half are the frequencies at the beginning
    blocks: Vec<Vec<f32>>,
    shapes: Vec<Shape>,
    has_floor: Vec<bool>,
    /// A channel without a floor may have frequencies for the other one of its pair.
    is_silent: Vec<bool>,
    /// Those of a part of the mapping
    channels: Vec<usize>,
    work: Work,
}

impl BlockDecoder {
    pub fn new(mut setup: Setup, channels: usize, block_sizes: [u16; 2]) -> Self {
        for floor in &mut setup.floors {
            floor.prepare(block_sizes);
        }
        // The original stops at the first one that is damaged. When it is used all the same, the
        // others are empty too.
        let complete = setup.books.iter().take_while(|book| book.is_complete());
        let mut books = complete.map(Codebook::table).collect::<Vec<_>>();
        books.resize_with(setup.books.len(), CodeTable::default);
        Self {
            block_sizes,
            books,
            floors: setup.floors,
            residues: setup.residues,
            mappings: setup.mappings,
            modes: setup.modes,
            transforms: block_sizes.map(|size| Transform::new(size.into())),
            blocks: vec![Vec::new(); channels],
            shapes: std::iter::repeat_with(Shape::default)
                .take(channels)
                .collect(),
            has_floor: vec![false; channels],
            is_silent: vec![true; channels],
            channels: Vec::new(),
            work: Work::default(),
        }
    }

    /// `vorbis_synthesis`: returns a block for each channel, `None` if the packet is damaged.
    pub fn decode(&mut self, packet: &[u8]) -> Option<&[Vec<f32>]> {
        let mut bits = Bits::new(packet);
        if bits.is_set()? {
            return None;
        }
        let mode = bits.read(digits(self.modes.len() as u32 - 1))?;
        let mode = self.modes.get(mode as usize)?;
        if mode.is_long {
            // Sizes of the blocks before and behind it, which are known anyway
            bits.read(2)?;
        }
        let size = usize::from(self.block_sizes[usize::from(mode.is_long)]);
        let mapping = &self.mappings[mode.mapping];

        for (channel, &part) in mapping.parts_of_channels.iter().enumerate() {
            let floor = &self.floors[mapping.parts[part].floor];
            let shape = &mut self.shapes[channel];
            let has_floor = floor.read_shape(&mut bits, &self.books, shape).is_some();
            self.has_floor[channel] = has_floor;
            self.is_silent[channel] = !has_floor;
        }
        for &[first, second] in &mapping.pairs {
            let are_silent = self.is_silent[first] && self.is_silent[second];
            self.is_silent[first] = are_silent;
            self.is_silent[second] = are_silent;
        }

        for block in &mut self.blocks {
            block.clear();
            block.resize(size / 2, 0.0);
        }
        for (index, part) in mapping.parts.iter().enumerate() {
            let channels = mapping.parts_of_channels.iter().enumerate();
            let channels = channels.filter(|channel| *channel.1 == index);
            self.channels.clear();
            self.channels.extend(channels.map(|(channel, _)| channel));
            self.residues[part.residue].decode(
                &mut bits,
                &self.books,
                &mut self.blocks,
                &mut self.channels,
                &self.is_silent,
                &mut self.work,
            );
        }
        for &pair in mapping.pairs.iter().rev() {
            if let Ok([first, second]) = self.blocks.get_disjoint_mut(pair) {
                separate(first, second);
            }
        }

        for (channel, &part) in mapping.parts_of_channels.iter().enumerate() {
            let block = &mut self.blocks[channel];
            if self.has_floor[channel] {
                let floor = &self.floors[mapping.parts[part].floor];
                floor.apply(&mut self.shapes[channel], mode.is_long, block);
                block.resize(size, 0.0);
                self.transforms[usize::from(mode.is_long)].transform(block);
            } else {
                block.clear();
                block.resize(size, 0.0);
            }
        }
        Some(&self.blocks)
    }
}

/// Two channels of a pair are saved as the louder one and the difference between them.
fn separate(first: &mut [f32], second: &mut [f32]) {
    for (first, second) in first.iter_mut().zip(second) {
        let (louder, difference) = (*first, *second);
        let other = if (louder > 0.0) == (difference > 0.0) {
            louder - difference
        } else {
            louder + difference
        };
        (*first, *second) = if difference > 0.0 {
            (louder, other)
        } else {
            (other, louder)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_are_separated() {
        let mut first = [5.0, 5.0, -5.0, -5.0, 0.0];
        let mut second = [2.0, -2.0, 2.0, -2.0, 0.0];
        separate(&mut first, &mut second);
        assert_eq!(first, [5.0, 3.0, -5.0, -3.0, 0.0]);
        assert_eq!(second, [3.0, 5.0, -3.0, -5.0, 0.0]);
    }
}
