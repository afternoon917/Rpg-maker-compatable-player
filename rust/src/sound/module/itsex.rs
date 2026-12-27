//! `src/loaders/itsex.c`: the sample compression of Impulse Tracker. Public domain
//! code by Olivier Lapicque, changed by the authors of libxmp.

use super::hio::Input;

/// The bits of one block
struct Bits<'a> {
    block: &'a [u8],
    at: usize,
    left: usize,
    bits: u32,
    count: i64,
}

impl<'a> Bits<'a> {
    /// `init_block`. `buffer` holds 64 KiB.
    fn new(buffer: &'a mut [u8], file: &mut Input) -> Option<Self> {
        let left = usize::from(file.read16l());
        if file.read(&mut buffer[..left]) < left {
            return None;
        }
        let padded = (left + 3) & !3;
        buffer.get_mut(left..padded)?.fill(0);
        Some(Self {
            block: buffer,
            at: 0,
            left,
            bits: 0,
            count: 0,
        })
    }

    /// `read_bits`
    fn read(&mut self, n: u8) -> Option<u32> {
        let mut n = u32::from(n);
        if n == 0 || n >= 32 {
            return None;
        }
        let mask = |n: u32| (1u32 << (n & 31)).wrapping_sub(1);
        let mut value = self.bits & mask(n);
        if self.count < i64::from(n) {
            let offset = self.count.clamp(0, 31) as u32;
            if self.left == 0 {
                return None;
            }
            let mut next = [0; 4];
            next.copy_from_slice(self.block.get(self.at..self.at + 4)?);
            self.bits = u32::from_le_bytes(next);
            let used = self.left.min(4);
            self.count = used as i64 * 8;
            self.at += 4;
            self.left -= used;
            n -= offset;
            value |= (self.bits & mask(n)) << offset;
        }
        self.bits >>= n & 31;
        self.count -= i64::from(n);
        Some(value)
    }
}

/// The next width of a value, from a number that says it without the width in use
fn width(code: u32, old: u8) -> u8 {
    let code = code as u8;
    if code < old {
        code
    } else {
        code.wrapping_add(1)
    }
}

/// `itsex_decompress8`. What could be unpacked before an error stays in `out`.
/// `it215`: a second sum
pub fn decompress8(file: &mut Input, out: &mut [u8], buffer: &mut [u8], it215: bool) -> Option<()> {
    for part in out.chunks_mut(0x8000) {
        let mut block = Bits::new(buffer, file)?;
        let mut left = 9u8;
        let (mut first, mut second) = (0u8, 0u8);
        let mut at = 0;
        while at < part.len() {
            let mut bits = block.read(left)? as u16;
            if left < 7 {
                if u32::from(bits) == 1 << (left - 1) {
                    bits = ((block.read(3)? + 1) & 0xff) as u16;
                    left = width(u32::from(bits), left);
                    continue;
                }
            } else if left < 9 {
                let top = (0xff >> (9 - left)) + 4;
                let bottom = top - 8;
                if bits > bottom && bits <= top {
                    bits -= bottom;
                    left = width(u32::from(bits), left);
                    continue;
                }
            } else if left >= 10 {
                at += 1;
                continue;
            } else if bits >= 256 {
                left = (bits as u8).wrapping_add(1);
                continue;
            }
            if left < 8 {
                let shift = 8 - u32::from(left);
                bits = (((bits << shift) as u8 as i8) >> shift) as u16;
            }
            first = first.wrapping_add(bits as u8);
            second = second.wrapping_add(first);
            part[at] = if it215 { second } else { first };
            at += 1;
        }
    }
    Some(())
}

/// `itsex_decompress16`. `out` holds little endian samples.
pub fn decompress16(
    file: &mut Input,
    out: &mut [u8],
    buffer: &mut [u8],
    it215: bool,
) -> Option<()> {
    for part in out.chunks_mut(0x4000 * 2) {
        let mut block = Bits::new(buffer, file)?;
        let mut left = 17u8;
        let (mut first, mut second) = (0i16, 0i16);
        let mut at = 0;
        while at < part.len() / 2 {
            let mut bits = block.read(left)?;
            if left < 7 {
                if bits == 1 << (left - 1) {
                    bits = block.read(4)? + 1;
                    left = width(bits, left);
                    continue;
                }
            } else if left < 17 {
                let top: u32 = (0xffff >> (17 - left)) + 8;
                let bottom = top.wrapping_sub(16) & 0xffff;
                if bits > bottom && bits <= (top & 0xffff) {
                    bits -= bottom;
                    left = width(bits, left);
                    continue;
                }
            } else if left >= 18 {
                at += 1;
                continue;
            } else if bits >= 0x10000 {
                left = (bits as u8).wrapping_add(1);
                continue;
            }
            if left < 16 {
                let shift = 16 - u32::from(left);
                bits = (((bits << shift) as u16 as i16) >> shift) as u32;
            }
            first = bits.wrapping_add(first as u32) as i16;
            second = second.wrapping_add(first);
            let value = if it215 { second } else { first };
            part[at * 2..at * 2 + 2].copy_from_slice(&value.to_le_bytes());
            at += 1;
        }
    }
    Some(())
}
