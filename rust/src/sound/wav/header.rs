//! The chunks in front of the samples: `drwav_init__internal` as the original calls it,
//! for files that begin with `RIFF`.

use std::io::{Seek, SeekFrom};

use super::read_up_to;
use crate::files::Stream;

pub const PCM: u16 = 1;
pub const MS_ADPCM: u16 = 2;
pub const IEEE_FLOAT: u16 = 3;
pub const A_LAW: u16 = 6;
pub const MU_LAW: u16 = 7;
pub const IMA_ADPCM: u16 = 0x11;
const EXTENSIBLE: u16 = 0xfffe;

const MAX_RATE: u32 = 384_000;
const MAX_CHANNELS: u16 = 256;
const MAX_BITS: u16 = 64;

/// What is known about the sound before its samples
#[derive(Debug)]
pub struct Header {
    /// The format tag, for an extensible format the one of its subformat
    pub tag: u16,
    pub channels: u16,
    pub rate: u32,
    pub block_align: u16,
    /// Bytes of a frame: `drwav_get_bytes_per_pcm_frame`. ADPCM does not use it.
    pub frame_size: u32,
    pub data_start: u64,
    pub data_size: u64,
    pub frames: u64,
}

/// The `fmt ` chunk
#[derive(Clone, Copy)]
struct Fmt {
    tag: u16,
    channels: u16,
    rate: u32,
    block_align: u16,
    bits: u16,
    /// The first two bytes of the subformat, 0 without one
    subformat: u16,
}

impl Header {
    /// Leaves `file` at the first sample.
    pub fn read(file: &mut Stream) -> Option<Self> {
        let start: [u8; 12] = read_array(file)?;
        if start[..4] != *b"RIFF" || start[8..] != *b"WAVE" {
            return None;
        }
        let mut position = start.len() as u64;
        let mut fmt = None;
        // Sample count of the `fact` chunk
        let mut fact = 0;
        let data_size = loop {
            // A file that ends here has no data chunk
            let chunk: [u8; 8] = read_array(file)?;
            position += 8;
            let id = &chunk[..4];
            let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            // Chunks have an even length
            let padded = u64::from(size) + u64::from(size % 2);
            let mut read = 0;
            match id {
                b"fmt " => {
                    let (new, count) = Fmt::read(file, size)?;
                    fmt = Some(new);
                    read = count;
                }
                b"data" => break size,
                b"fact" => {
                    if size < 4 {
                        return None;
                    }
                    fact = u32::from_le_bytes(read_array(file)?);
                    read = 4;
                }
                _ => {}
            }
            skip(file, padded - read)?;
            position += padded;
        };
        Self::new(file, fmt?, position, data_size, fact)
    }

    /// The checks and sizes after the chunks
    fn new(
        file: &mut Stream,
        fmt: Fmt,
        data_start: u64,
        data_size: u32,
        fact: u32,
    ) -> Option<Self> {
        let is_valid = (1..=MAX_RATE).contains(&fmt.rate)
            && (1..=MAX_CHANNELS).contains(&fmt.channels)
            && (1..=MAX_BITS).contains(&fmt.bits)
            && fmt.block_align != 0;
        if !is_valid {
            return None;
        }
        let tag = match fmt.tag {
            EXTENSIBLE => fmt.subformat,
            tag => tag,
        };
        let channels = u64::from(fmt.channels);
        let frame_size = if fmt.bits.is_multiple_of(8) {
            u32::from(fmt.bits) * u32::from(fmt.channels) / 8
        } else {
            u32::from(fmt.block_align)
        };
        let is_law = tag == A_LAW || tag == MU_LAW;
        if is_law && frame_size != u32::from(fmt.channels) {
            return None;
        }

        // A data chunk that claims more than there is ends with the file
        let mut data_size = u64::from(data_size);
        if let Ok(end) = file.seek(SeekFrom::End(0)) {
            let rest = end.saturating_sub(data_start);
            // The largest size stands for "not known": all that follows
            if data_size > rest || data_size == u64::from(u32::MAX) {
                data_size = rest;
            }
        }
        file.seek(SeekFrom::Start(data_start)).ok()?;

        let is_adpcm = tag == MS_ADPCM || tag == IMA_ADPCM;
        if !is_adpcm {
            data_size -= data_size % u64::from(frame_size);
        }
        // Only MS ADPCM believes the `fact` chunk
        let frames = if tag == MS_ADPCM && fact != 0 {
            u64::from(fact)
        } else if is_adpcm {
            let block_header = if tag == MS_ADPCM { 6 } else { 4 } * channels;
            let blocks = data_size.div_ceil(u64::from(fmt.block_align));
            let headers = blocks.checked_mul(block_header)?;
            if headers >= data_size {
                return None;
            }
            let frames = (data_size - headers).checked_mul(2)? / channels;
            // The header of an IMA block has one sample of its own
            frames + if tag == IMA_ADPCM { blocks } else { 0 }
        } else {
            data_size / u64::from(frame_size)
        };
        if is_adpcm && channels > 2 {
            return None;
        }
        Some(Self {
            tag,
            channels: fmt.channels,
            rate: fmt.rate,
            block_align: fmt.block_align,
            frame_size,
            data_start,
            data_size,
            frames,
        })
    }
}

impl Fmt {
    /// Returns also how many bytes of the chunk it has read or skipped, which is all of them.
    fn read(file: &mut Stream, size: u32) -> Option<(Self, u64)> {
        if size < 16 {
            return None;
        }
        let bytes: [u8; 16] = read_array(file)?;
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let mut fmt = Self {
            tag: word(0),
            channels: word(2),
            rate: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            block_align: word(12),
            bits: word(14),
            subformat: 0,
        };
        if size > 16 {
            let extension = u16::from_le_bytes(read_array(file)?);
            if extension > 0 {
                if fmt.tag == EXTENSIBLE {
                    if extension != 22 {
                        return None;
                    }
                    // Valid bits, channel mask and the subformat
                    let more: [u8; 22] = read_array(file)?;
                    fmt.subformat = u16::from_le_bytes([more[6], more[7]]);
                } else {
                    skip(file, extension.into())?;
                }
            }
            let rest = size.checked_sub(18 + u32::from(extension))?;
            if rest > i32::MAX as u32 {
                return None;
            }
            skip(file, rest.into())?;
        }
        Some((fmt, size.into()))
    }
}

fn read_array<const N: usize>(file: &mut Stream) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    (read_up_to(file, &mut bytes) == N).then_some(bytes)
}

/// Moves forward, also behind the end of the file.
fn skip(file: &mut Stream, count: u64) -> Option<()> {
    if count > 0 {
        file.seek(SeekFrom::Current(i64::try_from(count).ok()?))
            .ok()?;
    }
    Some(())
}
