//! Reading of the binary format (`LcfReader` of liblcf).

use super::{Error, Result};
use crate::text::Encoding;

/// Bytes that every file may cost, see [`Reader::charge`]. Empty entries of a list take 2 bytes
/// in a file and up to 504 in memory, this is enough for more than 100000 of them.
const SPARE_COST: u64 = 64 << 20;
/// Bytes that a file may cost in addition for each of its bytes.
const COST_PER_BYTE: u64 = 64;

/// Reads a file that is in memory.
///
/// The original reads from a `std::istream` and does not check for errors, so what it makes
/// of a damaged file depends on the state of the stream: at the end of the file nothing can
/// be read any more, and jumping back does not help. `eof`, `fail` and `offset` do the same.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    position: u64,
    /// What the original believes the position is. -1 after a jump that failed.
    offset: i64,
    eof: bool,
    fail: bool,
    encoding: Encoding,
    /// The last text, in UTF-8: the end of a text that is cut off shows what was there before.
    last_text: Vec<u8>,
    /// Set when the next text is read over the old value of its field and not over `last_text`.
    pub in_place: bool,
    cost_left: u64,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], encoding: Encoding) -> Self {
        Self {
            data,
            position: 0,
            offset: 0,
            eof: false,
            fail: false,
            encoding,
            last_text: Vec::new(),
            in_place: false,
            cost_left: SPARE_COST + COST_PER_BYTE * data.len() as u64,
        }
    }

    /// Accounts for memory that is allocated and for bytes that are read again. With a damaged
    /// file the original can need any amount of both; here that is an error.
    pub fn charge(&mut self, bytes: u64) -> Result<()> {
        self.cost_left = self
            .cost_left
            .checked_sub(bytes)
            .ok_or(Error("The file is damaged: its sizes are not possible"))?;
        Ok(())
    }

    /// False after the end of the file was reached. Nothing can be read any more then.
    pub fn good(&self) -> bool {
        !self.eof && !self.fail
    }

    pub fn eof(&self) -> bool {
        self.eof
    }

    pub fn tell(&self) -> u32 {
        self.offset as u32
    }

    fn rest(&self) -> &'a [u8] {
        match usize::try_from(self.position) {
            Ok(position) if self.good() => self.data.get(position..).unwrap_or(&[]),
            _ => &[],
        }
    }

    fn advance(&mut self, wanted: u64) -> usize {
        let count = wanted.min(self.rest().len() as u64);
        if count < wanted {
            // `istream::read` sets only the second flag when one was set before.
            self.eof |= self.good();
            self.fail = true;
        }
        self.position += count;
        self.offset += count as i64;
        count as usize
    }

    /// Fills `target` as far as there is data and leaves the rest of it as it was.
    pub fn bytes(&mut self, target: &mut [u8]) {
        let rest = self.rest();
        let count = self.advance(target.len() as u64);
        target[..count].copy_from_slice(&rest[..count]);
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = self.rest().first().copied();
        self.advance(1);
        byte
    }

    /// The next byte without reading it. 0xFF at the end of the file.
    pub fn peek(&mut self) -> u8 {
        let byte = self.rest().first().copied();
        if byte.is_none() {
            if self.good() {
                self.eof = true;
            } else {
                self.fail = true;
            }
        }
        byte.unwrap_or(0xFF)
    }

    /// A number in groups of 7 bits. 0 when the file ends in the middle or it is too long.
    pub fn int(&mut self) -> i32 {
        let mut value = 0i32;
        let mut count = 0;
        while let Some(byte) = self.byte() {
            value = value << 7 | i32::from(byte & 0x7F);
            count += 1;
            if byte & 0x80 == 0 {
                return if count > 5 { 0 } else { value };
            }
        }
        0
    }

    /// Like [`Reader::int`] with 64 bits.
    pub fn long_int(&mut self) -> u64 {
        let mut value = 0u64;
        let mut count = 0;
        while let Some(byte) = self.byte() {
            value = value << 7 | u64::from(byte & 0x7F);
            count += 1;
            if byte & 0x80 == 0 {
                return if count > 9 { 0 } else { value };
            }
        }
        0
    }

    /// Goes to a position from the start of the file.
    pub fn seek(&mut self, position: u64) -> Result<()> {
        self.jump(position as i64)
    }

    /// Goes forward, or back when the distance is negative.
    pub fn seek_by(&mut self, distance: i64) -> Result<()> {
        if (0..=32).contains(&distance) {
            self.advance(distance as u64);
            return Ok(());
        }
        self.jump(self.position as i64 + distance)
    }

    fn jump(&mut self, target: i64) -> Result<()> {
        self.eof = false;
        self.fail |= target < 0;
        if self.fail {
            self.offset = -1;
            return Ok(());
        }
        // Behind the end of the file is nothing that could be read again.
        let read = self.position.min(self.data.len() as u64);
        self.charge(read.saturating_sub(target as u64))?;
        self.position = target as u64;
        self.offset = target;
        Ok(())
    }

    /// Reads and ignores bytes.
    pub fn skip(&mut self, length: u32) {
        // The original does this one by one and stops at the end of the file. When that was
        // reached earlier, it tries as often as `length` says, which can take hours.
        if length > 0 {
            self.advance(u64::from(length));
        }
    }

    /// Reads `count` items of `N` bytes. Items after the end of the file are copies of the last
    /// one, or 0. (In the original they are whatever is in the memory: mostly the last one too,
    /// even when that belongs to the list before.)
    pub fn items<const N: usize, T>(
        &mut self,
        count: u32,
        convert: impl Fn([u8; N]) -> T,
    ) -> Result<Vec<T>> {
        let size = u64::from(count) * N as u64;
        self.charge(size.saturating_sub(self.rest().len() as u64))?;
        let mut item = [0; N];
        Ok((0..count)
            .map(|_| {
                self.bytes(&mut item);
                convert(item)
            })
            .collect())
    }

    /// Reads a text of `size` bytes. `size` is negative in damaged files.
    pub fn text(&mut self, size: i64) -> Result<String> {
        let mut text = std::mem::take(&mut self.last_text);
        let result = self.text_over(&mut text, size);
        self.last_text = text;
        result
    }

    /// Reads a text into a buffer that has the old one and is left with the new one.
    pub fn text_over(&mut self, buffer: &mut Vec<u8>, size: i64) -> Result<String> {
        let size = u64::try_from(size).map_err(|_| Error("The file is damaged: negative size"))?;
        self.charge(size.saturating_sub(self.rest().len() as u64))?;
        buffer.resize(size as usize, 0);
        self.bytes(buffer);
        let text = if buffer.is_empty() {
            String::new()
        } else {
            self.encoding.decode(buffer)
        };
        buffer.clear();
        buffer.extend_from_slice(text.as_bytes());
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(data: &[u8]) -> Reader<'_> {
        Reader::new(data, Encoding::for_name("1252").unwrap())
    }

    #[test]
    fn numbers() {
        let mut file = reader(&[0x05, 0x81, 0x00, 0x8F, 0xFF, 0xFF, 0xFF, 0x7F, 0x81]);
        assert_eq!((file.int(), file.int(), file.int()), (5, 128, -1));
        assert_eq!((file.int(), file.eof(), file.good()), (0, true, false));
        let too_long = [0x81, 0x80, 0x80, 0x80, 0x80, 0x01];
        assert_eq!(reader(&too_long).int(), 0);
        assert_eq!(reader(&too_long).long_int(), (1 << 35) + 1);
    }

    #[test]
    fn a_text_that_is_cut_off_ends_with_the_text_before() {
        let mut file = reader(b"previous\x41");
        assert_eq!(file.text(8).unwrap(), "previous");
        assert_eq!(file.text(10).unwrap(), "Arevious\0\0");
        assert!(file.eof());
    }

    #[test]
    fn jumping_back_after_the_end_fails() {
        let mut file = reader(&[1, 2, 3]);
        file.skip(9);
        assert_eq!((file.tell(), file.eof()), (3, true));
        file.seek(0).unwrap();
        assert_eq!((file.tell(), file.eof(), file.int()), (u32::MAX, false, 0));
    }

    #[test]
    fn impossible_sizes_are_an_error() {
        assert!(reader(&[1]).text(1 << 31).is_err());
        assert!(reader(&[1]).text(-1).is_err());
        assert!(reader(&[1]).items(u32::MAX, u8::from_le_bytes).is_err());
        let mut file = reader(&[0; 1000]);
        assert!((0..1_000_000).any(|_| file.seek(1000).and(file.seek(0)).is_err()));
    }

    #[test]
    fn a_jump_behind_the_end_costs_nothing() {
        let mut file = reader(&[1, 2, 3]);
        file.seek(u32::MAX.into()).unwrap();
        file.seek(1).unwrap();
        assert_eq!(file.int(), 2);
    }
}
