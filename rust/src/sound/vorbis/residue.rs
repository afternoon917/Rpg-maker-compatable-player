//! The residue: the frequencies of a block in detail, before the floor makes them loud.
//!
//! After `res0.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD licence.

use std::slice::from_mut;

use super::bits::Bits;
use super::codebook::{CodeTable, Codebook};

pub struct Residue {
    order: Order,
    /// The part of the frequencies that it has
    start: usize,
    end: usize,
    /// How many frequencies have a class together
    part_size: usize,
    class_book: usize,
    /// For each class the books that are used one after another. Each makes it more exact.
    classes: Vec<[Option<usize>; PASSES]>,
}

const PASSES: usize = 8;

/// How the frequencies of the channels are sorted
#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    /// Those of a vector are spread over the part.
    Spread,
    Plain,
    /// The first frequency of all channels, then the second one of all...
    Interleaved,
}

/// Memory that is used for all blocks
#[derive(Default)]
pub struct Work {
    /// The class of each part, for one channel after the other
    classes: Vec<u8>,
    interleaved: Vec<f32>,
}

impl Residue {
    /// `res0_unpack`
    pub fn read(bits: &mut Bits, books: &[Codebook]) -> Option<Self> {
        let order = match bits.read(16)? {
            0 => Order::Spread,
            1 => Order::Plain,
            2 => Order::Interleaved,
            _ => return None,
        };
        let (start, end) = (bits.read(24)? as usize, bits.read(24)? as usize);
        let part_size = bits.read(24)? as usize + 1;
        let class_count = bits.read(6)? + 1;
        let class_book = bits.index(8, books.len())?;
        let passes = (0..class_count).map(|_| {
            let low = bits.read(3)?;
            let has_more = bits.is_set()?;
            Some(if has_more {
                bits.read(5)? << 3 | low
            } else {
                low
            })
        });
        let passes = passes.collect::<Option<Vec<_>>>()?;
        let mut classes = vec![[None; PASSES]; passes.len()];
        for (class, passes) in classes.iter_mut().zip(passes) {
            for (pass, book) in class.iter_mut().enumerate() {
                if passes >> pass & 1 == 1 {
                    let index = bits.index(8, books.len())?;
                    if !books[index].has_vectors() {
                        return None;
                    }
                    *book = Some(index);
                }
            }
        }
        let book = &books[class_book];
        let combinations = class_count.checked_pow(book.dimensions);
        let fits = combinations.is_some_and(|combinations| combinations <= book.entries);
        (book.dimensions > 0 && fits).then_some(Self {
            order,
            start,
            end,
            part_size,
            class_book,
            classes,
        })
    }

    /// `res0_inverse`, `res1_inverse` and `res2_inverse`: adds the frequencies of some `channels`
    /// to their `spectra`. `is_silent` tells for all channels whether there is nothing to read.
    pub fn decode(
        &self,
        bits: &mut Bits,
        books: &[CodeTable],
        spectra: &mut [Vec<f32>],
        channels: &mut Vec<usize>,
        is_silent: &[bool],
        work: &mut Work,
    ) {
        if self.order != Order::Interleaved {
            channels.retain(|&channel| !is_silent[channel]);
            self.read_parts(bits, books, spectra, channels, 1, &mut work.classes);
            return;
        }
        if channels.iter().all(|&channel| is_silent[channel]) {
            return;
        }
        let interleaved = &mut work.interleaved;
        interleaved.clear();
        interleaved.resize(channels.len() * spectra[0].len(), 0.0);
        let (buffer, count) = (from_mut(interleaved), channels.len());
        self.read_parts(bits, books, buffer, &[0], count, &mut work.classes);
        for (index, &channel) in channels.iter().enumerate() {
            let values = interleaved[index..].iter().step_by(count);
            for (sum, value) in spectra[channel].iter_mut().zip(values) {
                *sum = *value;
            }
        }
    }

    /// `_01inverse`. Ends early if the packet does. Each value of `spectra` is one of a group of
    /// `group` channels.
    fn read_parts(
        &self,
        bits: &mut Bits,
        books: &[CodeTable],
        spectra: &mut [Vec<f32>],
        channels: &[usize],
        group: usize,
        classes: &mut Vec<u8>,
    ) -> Option<()> {
        let end = self.end.min(spectra[0].len());
        let part_count = end.saturating_sub(self.start) / self.part_size;
        let class_book = &books[self.class_book];
        let classes_per_code = class_book.dimensions();
        if part_count == 0 || classes_per_code == 0 {
            // The original divides by 0 if the codebook is a damaged one.
            return Some(());
        }
        classes.resize(channels.len() * part_count, 0);
        // The original counts only as far as there are books, but then there is nothing to do.
        for pass in 0..PASSES {
            if pass > 0
                && self
                    .classes
                    .iter()
                    .all(|books| books[pass..] == [None; PASSES][pass..])
            {
                break;
            }
            for first in (0..part_count).step_by(classes_per_code) {
                let parts = first..part_count.min(first + classes_per_code);
                if pass == 0 {
                    for classes in classes.chunks_exact_mut(part_count) {
                        let code = class_book.read(bits)?;
                        self.split_classes(code, classes_per_code, &mut classes[parts.clone()])?;
                    }
                }
                for part in parts {
                    let start = self.start + part * self.part_size;
                    // The original does not begin in the middle of a group.
                    let place = start / group * group..(start + self.part_size) / group * group;
                    for (index, &channel) in channels.iter().enumerate() {
                        let class = classes[index * part_count + part];
                        let Some(book) = self.classes[usize::from(class)][pass] else {
                            continue;
                        };
                        let sums = &mut spectra[channel][place.clone()];
                        if self.order == Order::Spread {
                            books[book].add_spread_vectors(bits, sums)?;
                        } else {
                            books[book].add_vectors(bits, sums)?;
                        }
                    }
                }
            }
        }
        Some(())
    }

    /// The digits of a number are the classes. Not all of them are used at the end.
    fn split_classes(&self, code: u32, count: usize, classes: &mut [u8]) -> Option<()> {
        let class_count = self.classes.len() as u32;
        let unused = (count - classes.len()) as u32;
        let mut rest = code / class_count.pow(unused);
        for class in classes.iter_mut().rev() {
            *class = (rest % class_count) as u8;
            rest /= class_count;
        }
        (rest == 0).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::bits::tests::Writer;
    use super::super::codebook::MOST_VALUES;
    use super::*;

    /// A codebook with 16 entries of 4 digits, one for the classes and one with vectors of two
    /// numbers from 0 to 3
    fn books() -> Vec<Codebook> {
        let mut writer = Writer::default();
        for has_vectors in [false, true] {
            writer.put(0x56_43_42, 24).put(2, 16).put(16, 24).put(0, 2);
            for _ in 0..16 {
                writer.put(3, 5);
            }
            if has_vectors {
                // 1.0 is 2^20 * 2^-20.
                writer.put(1, 4).put(0, 32).put(768 << 21 | 1 << 20, 32);
                writer.put(1, 4).put(0, 1);
                writer.put(0, 2).put(1, 2).put(2, 2).put(3, 2);
            } else {
                writer.put(0, 4);
            }
        }
        let mut bits = Bits::new(&writer.bytes);
        let mut room = MOST_VALUES;
        let books = (0..2).map(|_| Codebook::read(&mut bits, &mut room).unwrap());
        books.collect()
    }

    /// Three classes: nothing, one pass and two passes. Three parts of 4 frequencies.
    fn residue(kind: u32) -> Residue {
        let mut writer = Writer::default();
        writer.put(kind, 16).put(0, 24).put(12, 24).put(3, 24);
        writer.put(2, 6).put(0, 8);
        writer.put(0, 4).put(1, 4).put(3, 4);
        writer.put(1, 8).put(1, 8).put(1, 8);
        Residue::read(&mut Bits::new(&writer.bytes), &books()).unwrap()
    }

    fn decode(kind: u32, codes: &[u32], is_silent: &[bool]) -> Vec<Vec<f32>> {
        let mut writer = Writer::default();
        for code in codes {
            // The codes are in order, with the highest digit first.
            writer.put(code.reverse_bits() >> 28, 4);
        }
        let tables = books().iter().map(Codebook::table).collect::<Vec<_>>();
        let size = if kind == 2 { 6 } else { 12 };
        let mut spectra = vec![vec![0.0; size]; is_silent.len()];
        let mut channels = (0..is_silent.len()).collect();
        let mut bits = Bits::new(&writer.bytes);
        let mut work = Work::default();
        let residue = residue(kind);
        residue.decode(
            &mut bits,
            &tables,
            &mut spectra,
            &mut channels,
            is_silent,
            &mut work,
        );
        spectra
    }

    /// The code of a vector with these numbers
    const fn vector(first: u32, second: u32) -> u32 {
        second << 2 | first
    }

    #[test]
    fn passes_are_added() {
        // Classes 0, 1 and 2
        let classes = [1, 2 * 3];
        let first = [vector(1, 2), vector(3, 0), vector(1, 1), vector(2, 2)];
        let codes = [
            &classes[..1],
            &first[..2],
            &classes[1..],
            &first[2..],
            &[vector(3, 3); 2],
        ];
        let codes = codes.concat();
        let zeros = [0.0; 4];
        let plain = [&zeros[..], &[1.0, 2.0, 3.0, 0.0], &[4.0, 4.0, 5.0, 5.0]].concat();
        assert_eq!(decode(1, &codes, &[false]), std::slice::from_ref(&plain));
        assert_eq!(decode(1, &codes, &[true, false]), [vec![0.0; 12], plain]);
        let spread = [&zeros[..], &[1.0, 3.0, 2.0, 0.0], &[4.0, 5.0, 4.0, 5.0]].concat();
        assert_eq!(decode(0, &codes, &[false]), [spread]);
        let pair = [
            vec![0.0, 0.0, 1.0, 3.0, 4.0, 5.0],
            vec![0.0, 0.0, 2.0, 0.0, 4.0, 5.0],
        ];
        assert_eq!(decode(2, &codes, &[true, false]), pair);
        assert_eq!(
            decode(2, &codes, &[true, true]),
            [vec![0.0; 6], vec![0.0; 6]]
        );
    }

    #[test]
    fn what_was_read_before_the_end_is_kept() {
        let codes = [3, 0, vector(1, 2), vector(3, 1)];
        let mut expected = vec![0.0; 12];
        expected[..4].copy_from_slice(&[1.0, 2.0, 3.0, 1.0]);
        assert_eq!(
            decode(1, &codes, &[false, false]),
            [expected, vec![0.0; 12]]
        );
        // 9 is more than two classes can be.
        assert_eq!(decode(1, &[9, 1, 1], &[false]), [vec![0.0; 12]]);
    }
}
