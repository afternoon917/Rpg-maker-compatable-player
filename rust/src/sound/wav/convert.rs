//! Samples of a fixed size to 16 bits, as dr_wav converts them.
//!
//! From dr_wav 0.14.6 by David Reid (public domain or MIT No Attribution). Its tables for
//! A-law and mu-law are those of ITU-T G.711, here calculated.

use super::header;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    /// Integers of 1 byte are unsigned, larger ones signed. More than 8 bytes are silence.
    Integer(usize),
    /// Only 4 and 8 bytes are known, the rest is silence.
    Float(usize),
    ALaw,
    MuLaw,
}

impl Conversion {
    /// `None` for a format that cannot be read. `size` is the bytes of one sample.
    pub fn of(tag: u16, size: u32) -> Option<Self> {
        let size = size as usize;
        match tag {
            header::PCM => Some(Self::Integer(size)),
            header::IEEE_FLOAT => Some(Self::Float(size)),
            header::A_LAW => Some(Self::ALaw),
            header::MU_LAW => Some(Self::MuLaw),
            _ => None,
        }
    }

    /// `data` has one sample for each of `out`.
    pub fn convert(self, data: &[u8], out: &mut [i16]) {
        match self {
            Self::Integer(1) => each(data, out, |[byte]| (i16::from(byte) - 128) << 8),
            Self::Integer(2) => each(data, out, i16::from_le_bytes),
            Self::Integer(3) => each(data, out, |[_, low, high]| i16::from_le_bytes([low, high])),
            Self::Integer(4) => {
                each(data, out, |[_, _, low, high]| {
                    i16::from_le_bytes([low, high])
                });
            }
            // The two highest bytes
            Self::Integer(size @ 5..=8) => {
                for (out, sample) in out.iter_mut().zip(data.chunks_exact(size)) {
                    *out = i16::from_le_bytes([sample[size - 2], sample[size - 1]]);
                }
            }
            // `as` cuts towards zero, stops at the limits and makes 0 of NaN, like dr_wav
            Self::Float(4) => each(data, out, |bytes| {
                (f32::from_le_bytes(bytes) * 32768.0) as i16
            }),
            Self::Float(8) => each(data, out, |bytes| {
                (f64::from_le_bytes(bytes) * 32768.0) as i16
            }),
            Self::Integer(_) | Self::Float(_) => out.fill(0),
            Self::ALaw => each(data, out, |[byte]| A_LAW[usize::from(byte)]),
            Self::MuLaw => each(data, out, |[byte]| MU_LAW[usize::from(byte)]),
        }
    }
}

fn each<const N: usize>(data: &[u8], out: &mut [i16], sample: impl Fn([u8; N]) -> i16) {
    for (out, bytes) in out.iter_mut().zip(data.as_chunks::<N>().0) {
        *out = sample(*bytes);
    }
}

const A_LAW: [i16; 256] = {
    let mut table = [0; 256];
    let mut code = 0;
    while code < 256 {
        let bits = code as u8 ^ 0x55;
        let step = ((bits & 0x0f) as i16) << 4;
        let segment = (bits & 0x70) >> 4;
        let size = match segment {
            0 => step + 8,
            _ => (step + 0x108) << (segment - 1),
        };
        table[code] = if bits & 0x80 != 0 { size } else { -size };
        code += 1;
    }
    table
};

const MU_LAW: [i16; 256] = {
    let mut table = [0; 256];
    let mut code = 0;
    while code < 256 {
        let bits = !(code as u8);
        let size = ((((bits & 0x0f) as i16) << 3) + 0x84) << ((bits & 0x70) >> 4);
        table[code] = if bits & 0x80 != 0 {
            0x84 - size
        } else {
            size - 0x84
        };
        code += 1;
    }
    table
};
