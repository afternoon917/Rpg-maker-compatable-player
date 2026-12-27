//! Tracker music: MOD, XM, S3M and IT files. A port of the parts of libxmp-lite 4.7.4 that
//! `src/decoder_xmp.cpp` uses, with the same samples as the library, bit by bit.
//!
//! ```text
//! load (mod_load, xm_load, s3m_load, it_load) -> scan -> player (read_event, effects, flow)
//!                                                          -> virt -> mixer (paint, wrap)
//! ```

mod effects;
mod filter;
mod flow;
mod format;
mod hio;
mod it_load;
mod itsex;
mod lfo;
mod load;
mod midi;
mod mixer;
mod mod_load;
mod paint;
mod period;
mod player;
mod read_event;
mod rng;
mod s3m_load;
mod sample;
mod scan;
mod tables;
#[cfg(test)]
mod tests;
mod virt;
mod wrap;
mod xm_load;

use std::io::{Read, Seek, SeekFrom};

use player::Player;
use rng::Rng;

use super::decoder::Source;
use super::{Broken, Format};
use crate::files::Stream;

/// `XMPDecoder` asks for nothing else than this
const FORMAT: Format = Format {
    rate: mixer::RATE as u32,
    channels: 2,
};
/// Nothing behind this much of a file is read
const MOST_FILE_BYTES: u64 = 512 << 20;

/// A tracker module that plays: `XMPDecoder`
pub struct Module {
    player: Box<Player>,
    /// How many samples of the current frame have been given out
    taken: usize,
    /// Samples of the current frame
    frame: usize,
    finished: bool,
    looping: bool,
    loop_count: i32,
}

/// `XMPDecoder::IsModule`: whether the file starts like a module. It is asked about any file
/// that is not another known sound. The stream is back at its start afterwards.
pub fn is_module(file: &mut Stream) -> bool {
    let mut start_of = || -> Option<Vec<u8>> {
        file.seek(SeekFrom::Start(0)).ok()?;
        let mut start = Vec::new();
        file.by_ref()
            .take(load::TEST_BYTES as u64)
            .read_to_end(&mut start)
            .ok()?;
        Some(start)
    };
    let start = start_of();
    file.seek(SeekFrom::Start(0)).is_ok() && start.is_some_and(|start| load::test(&start))
}

impl Module {
    /// `XMPDecoder::Open`. `None` if the file cannot be loaded.
    pub fn open(mut file: Stream) -> Option<Self> {
        // A stream in memory of the original does not move behind its end
        let clamps = !matches!(file, Stream::File(_));
        file.seek(SeekFrom::Start(0)).ok()?;
        let mut data = Vec::new();
        file.take(MOST_FILE_BYTES).read_to_end(&mut data).ok()?;
        let song = load::load(&data, clamps)?;
        Some(Self {
            player: Box::new(Player::new(song, Rng::from_clock())),
            taken: 0,
            frame: 0,
            finished: false,
            looping: false,
            loop_count: 0,
        })
    }
}

impl Source for Module {
    fn format(&self) -> Format {
        FORMAT
    }

    /// `XMPDecoder::FillBuffer`
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        if self.finished {
            return Ok(0);
        }
        let mut filled = 0;
        while filled < samples.len() {
            if self.taken == self.frame {
                if self.player.play_frame().is_none() {
                    self.finished = true;
                    break;
                }
                if self.player.loop_count() != self.loop_count {
                    if !self.looping {
                        self.finished = true;
                        break;
                    }
                    self.loop_count = self.player.loop_count();
                }
                self.taken = 0;
                self.frame = self.player.mixer.frame().len();
            }
            let rest = &self.player.mixer.frame()[self.taken..self.frame];
            let count = rest.len().min(samples.len() - filled);
            samples[filled..filled + count].copy_from_slice(&rest[..count]);
            self.taken += count;
            filled += count;
        }
        Ok(filled)
    }

    /// `AudioDecoderBase::Rewind`, with the count that `Decode` adds before it
    fn rewind(&mut self) {
        if self.finished && self.looping {
            self.loop_count = self.loop_count.saturating_add(1);
        }
        self.player.restart();
        self.taken = 0;
        self.frame = 0;
        self.finished = false;
    }

    fn is_finished(&self) -> bool {
        self.finished
    }

    /// `XMPDecoder::GetTicks`
    fn ticks(&self) -> i32 {
        (i64::from(self.player.time()) * i64::from(mixer::RATE) / 1000) as i32
    }

    /// Without it the module ends where it would start again.
    fn set_looping(&mut self, is_looping: bool) {
        self.looping = is_looping;
    }

    fn loop_count(&self) -> Option<i32> {
        Some(self.loop_count)
    }

    fn seed(&mut self, seed: u32) {
        self.player.rng = Rng::from_seed(seed);
    }
}
