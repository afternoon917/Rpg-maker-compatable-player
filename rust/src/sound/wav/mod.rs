//! WAV files: `src/decoder_drwav.cpp` and the parts of dr_wav that it uses.
//!
//! Ported from dr_wav 0.14.6 by David Reid (public domain or MIT No Attribution).
//!
//! The original opens a file with `DRWAV_SEQUENTIAL`: what follows the data chunk is never
//! looked at.

mod adpcm;
mod convert;
mod header;
#[cfg(test)]
mod tests;

use std::io::{self, Read, Seek, SeekFrom};

use self::adpcm::{ImaAdpcm, MsAdpcm};
use self::convert::Conversion;
use self::header::Header;
use super::decoder::Source;
use super::{Broken, Format};
use crate::files::Stream;

/// What is read at once from a file whose samples have to be converted. A frame that is
/// larger cannot be read, as in dr_wav.
const PIECE: usize = 4096;

pub struct Wav {
    file: Stream,
    format: Format,
    encoding: Encoding,
    /// Where the samples start in the file
    data_start: u64,
    data_size: u64,
    /// Bytes of the data that are not read yet. Not counted for ADPCM.
    data_left: u64,
    /// Frames of the whole sound, and how many of them are read
    frames: u64,
    position: u64,
    is_finished: bool,
    ticks: i32,
}

enum Encoding {
    /// Every frame has the same size.
    Samples {
        frame_size: u32,
        conversion: Conversion,
    },
    Ms(MsAdpcm),
    Ima(ImaAdpcm),
    /// A format that nobody reads: the sound ends at once.
    Unreadable,
}

impl Wav {
    /// `Open`. `None` if the file is none that can be played.
    pub fn open(mut file: Stream) -> Option<Self> {
        let header = Header::read(&mut file)?;
        let format = Format {
            rate: header.rate,
            channels: header.channels.into(),
        };
        Some(Self {
            format,
            encoding: Encoding::of(&header),
            data_start: header.data_start,
            data_size: header.data_size,
            data_left: header.data_size,
            frames: header.frames,
            position: 0,
            is_finished: false,
            ticks: 0,
            file,
        })
    }

    /// `drwav_read_pcm_frames_s16`. `samples` has room for whole frames only.
    fn read_frames(&mut self, samples: &mut [i16]) -> usize {
        let channels = self.format.channels;
        let block = adpcm::Frames {
            out: samples,
            done: 0,
            channels,
            position: &mut self.position,
            end: self.frames,
        };
        match &mut self.encoding {
            Encoding::Ms(decoder) => decoder.read(&mut self.file, block),
            Encoding::Ima(decoder) => decoder.read(&mut self.file, block),
            &mut Encoding::Samples {
                frame_size,
                conversion,
            } => self.read_samples(samples, frame_size, conversion),
            Encoding::Unreadable => 0,
        }
    }

    /// `drwav_read_pcm_frames_s16__pcm` and its siblings, with `drwav_read_raw`
    fn read_samples(
        &mut self,
        samples: &mut [i16],
        frame_size: u32,
        conversion: Conversion,
    ) -> usize {
        let channels = self.format.channels;
        let frame_size = frame_size as usize;
        let room = samples.len() / channels;
        let mut piece = [0; PIECE];
        let mut done = 0;
        while done < room {
            let frames = (room - done).min(PIECE / frame_size);
            let frames = (frames as u64).min(self.frames.saturating_sub(self.position));
            let size = (frames * frame_size as u64).min(self.data_left) as usize;
            let read = read_up_to(&mut self.file, &mut piece[..size]);
            self.data_left -= read as u64;
            self.position = (self.data_size - self.data_left) / frame_size as u64;
            let frames = read / frame_size;
            if frames == 0 {
                break;
            }
            let out = &mut samples[done * channels..(done + frames) * channels];
            conversion.convert(&piece[..frames * frame_size], out);
            done += frames;
        }
        done
    }
}

impl Encoding {
    fn of(header: &Header) -> Self {
        match header.tag {
            header::MS_ADPCM => Self::Ms(MsAdpcm::new(header.block_align)),
            header::IMA_ADPCM => Self::Ima(ImaAdpcm::new(header.block_align)),
            tag => {
                let channels = u32::from(header.channels);
                let size = header.frame_size;
                let fits =
                    (channels..=PIECE as u32).contains(&size) && size.is_multiple_of(channels);
                match Conversion::of(tag, size / channels) {
                    Some(conversion) if fits => Self::Samples {
                        frame_size: size,
                        conversion,
                    },
                    _ => Self::Unreadable,
                }
            }
        }
    }
}

impl Source for Wav {
    fn format(&self) -> Format {
        self.format
    }

    /// `FillBuffer`. A buffer that ends within a frame ends the sound too.
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        if self.is_finished {
            return Ok(0);
        }
        let channels = self.format.channels;
        let whole = samples.len() / channels * channels;
        let frames = match whole {
            0 => 0,
            _ => self.read_frames(&mut samples[..whole]),
        };
        // The original counts in an `int`, which overflows after half a day
        self.ticks = self.ticks.wrapping_add(frames as i32);
        let read = frames * channels;
        if read < samples.len() {
            self.is_finished = true;
        }
        Ok(read)
    }

    /// `Seek(0)` with `drwav_seek_to_pcm_frame`
    fn rewind(&mut self) {
        self.is_finished = false;
        self.ticks = 0;
        // ADPCM goes back only if a frame was read. A block that could not be decoded stays.
        let is_adpcm = matches!(self.encoding, Encoding::Ms(_) | Encoding::Ima(_));
        if self.frames == 0 || is_adpcm && self.position == 0 {
            return;
        }
        if self.file.seek(SeekFrom::Start(self.data_start)).is_err() {
            return;
        }
        match &mut self.encoding {
            Encoding::Ms(decoder) => *decoder = MsAdpcm::new(decoder.block_align),
            Encoding::Ima(decoder) => *decoder = ImaAdpcm::new(decoder.block_align),
            Encoding::Samples { .. } | Encoding::Unreadable => {}
        }
        self.position = 0;
        self.data_left = self.data_size;
    }

    fn is_finished(&self) -> bool {
        self.is_finished
    }

    fn ticks(&self) -> i32 {
        self.ticks
    }
}

/// Fills `buffer` unless the file ends or cannot be read. Returns how many bytes it got.
fn read_up_to(file: &mut impl Read, buffer: &mut [u8]) -> usize {
    let mut size = 0;
    while size < buffer.len() {
        match file.read(&mut buffer[size..]) {
            Ok(0) => break,
            Ok(count) => size += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    size
}
