//! Writing of the binary format (`LcfWriter` of liblcf).

use super::Engine;
use crate::text::Encoding;

pub(crate) struct Writer {
    pub out: Vec<u8>,
    pub engine: Engine,
    encoding: Encoding,
}

impl Writer {
    pub fn new(engine: Engine, encoding: Encoding) -> Self {
        Self {
            out: Vec::new(),
            engine,
            encoding,
        }
    }

    /// Writes a number in groups of 7 bits, the highest group first.
    pub fn int(&mut self, value: i32) {
        self.long_int(u64::from(value as u32));
    }

    /// Like [`Writer::int`] with 64 bits.
    pub fn long_int(&mut self, value: u64) {
        let groups = (64 - (value | 1).leading_zeros()).div_ceil(7);
        for group in (0..groups).rev() {
            let more = if group > 0 { 0x80 } else { 0 };
            self.out.push((value >> (group * 7)) as u8 & 0x7F | more);
        }
    }

    pub fn text(&mut self, text: &str) {
        if !text.is_empty() {
            self.out.extend_from_slice(&self.encoding.encode(text));
        }
    }

    /// Writes the size of what `write` writes and then that.
    pub fn sized(&mut self, write: impl FnOnce(&mut Self)) {
        let start = self.out.len();
        write(self);
        let end = self.out.len();
        self.int((end - start) as i32);
        let size_bytes = self.out.len() - end;
        self.out[start..].rotate_right(size_bytes);
    }

    /// Writes only the size of what `write` writes.
    pub fn size_of(&mut self, write: impl FnOnce(&mut Self)) {
        let start = self.out.len();
        write(self);
        let size = self.out.len() - start;
        self.out.truncate(start);
        self.int(size as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::new(Engine::Rm2k3, Encoding::for_name("1252").unwrap());
        write(&mut writer);
        writer.out
    }

    #[test]
    fn numbers() {
        assert_eq!(written(|w| w.int(0)), [0]);
        assert_eq!(written(|w| w.int(127)), [0x7F]);
        assert_eq!(written(|w| w.int(128)), [0x81, 0x00]);
        assert_eq!(written(|w| w.int(-1)), [0x8F, 0xFF, 0xFF, 0xFF, 0x7F]);
        let gap = 0x8_0000_0000 - 3;
        assert_eq!(written(|w| w.long_int(gap)), [0xFF, 0xFF, 0xFF, 0xFF, 0x7D]);
    }

    #[test]
    fn sizes_come_first() {
        assert_eq!(written(|w| w.sized(|w| w.text("ab"))), b"\x02ab");
        assert_eq!(written(|w| w.size_of(|w| w.text("ab"))), b"\x02");
        assert_eq!(
            written(|w| w.sized(|w| w.text(&"x".repeat(200))))[..3],
            *b"\x81\x48x"
        );
    }
}
