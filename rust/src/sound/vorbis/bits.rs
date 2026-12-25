//! Numbers of any size in a packet, the lowest digit first: `bitwise.c` of libogg 1.3.5, by the
//! Xiph.Org Foundation, BSD licence.

#[derive(Clone)]
pub struct Bits<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Bits<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// The next 32 bits, with zeros behind the end: `oggpack_look`
    #[inline]
    pub fn peek(&self) -> u32 {
        let rest = &self.bytes[self.position / 8..];
        let bytes = rest.first_chunk().copied().unwrap_or_else(|| {
            let mut bytes = [0; 8];
            bytes[..rest.len()].copy_from_slice(rest);
            bytes
        });
        (u64::from_le_bytes(bytes) >> (self.position % 8)) as u32
    }

    /// Up to 32 bits: `oggpack_read`
    #[inline]
    pub fn read(&mut self, count: u32) -> Option<u32> {
        let number = u64::from(self.peek()) & ((1 << count) - 1);
        self.skip(count.into())?;
        Some(number as u32)
    }

    pub fn is_set(&mut self) -> Option<bool> {
        Some(self.read(1)? == 1)
    }

    /// A number that has to be less than `limit`
    pub fn index(&mut self, count: u32, limit: usize) -> Option<usize> {
        let index = self.read(count)? as usize;
        (index < limit).then_some(index)
    }

    pub fn rest(&self) -> u64 {
        (self.bytes.len() * 8 - self.position) as u64
    }

    /// If there are less, nothing can be read any more.
    #[inline]
    pub fn skip(&mut self, count: u64) -> Option<()> {
        let is_there = count <= self.rest();
        self.position = if is_there {
            self.position + count as usize
        } else {
            self.bytes.len() * 8
        };
        is_there.then_some(())
    }
}

/// `ov_ilog`: digits of a number in the binary system
pub fn digits(number: u32) -> u32 {
    u32::BITS - number.leading_zeros()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes the bits that [`Bits`] reads.
    #[derive(Default)]
    pub struct Writer {
        pub bytes: Vec<u8>,
        size: usize,
    }

    impl Writer {
        pub fn put(&mut self, number: u32, count: u32) -> &mut Self {
            for digit in 0..count {
                if self.size.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                *self.bytes.last_mut().unwrap() |= ((number >> digit & 1) as u8) << (self.size % 8);
                self.size += 1;
            }
            self
        }
    }

    #[test]
    fn numbers_come_back() {
        let mut writer = Writer::default();
        let numbers = [
            (5, 3),
            (0, 0),
            (0xfedc_ba98, 32),
            (1, 1),
            (0x1234, 13),
            (77, 7),
        ];
        for (number, count) in numbers {
            writer.put(number, count);
        }
        let mut bits = Bits::new(&writer.bytes);
        for (number, count) in numbers {
            assert_eq!(bits.read(count), Some(number));
        }
        assert_eq!((bits.rest(), bits.read(9)), (0, None));
        assert_eq!((bits.peek(), bits.read(0)), (0, Some(0)));
    }

    #[test]
    fn nothing_is_left_after_a_number_that_does_not_fit() {
        let mut bits = Bits::new(&[0xff, 0x0f]);
        assert_eq!((bits.read(10), bits.peek()), (Some(0x3ff), 3));
        assert_eq!((bits.read(7), bits.read(1)), (None, None));
    }
}
