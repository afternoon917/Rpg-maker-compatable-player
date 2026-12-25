//! Reads a sound file: `AudioDecoder::Create` of `src/audio_decoder.cpp` and
//! `src/audio_decoder_base.cpp`.

use std::io::{Read, Seek, SeekFrom};

use super::midi::{self, Synth};
use super::volume::{Stereo, Volume};
use super::{Broken, Format, Kind, mp3, opus, vorbis, wav};
use crate::engine::output;
use crate::files::Stream;

/// The samples of a file that is not MIDI: what the decoders of the original do themselves.
pub trait Source: Send {
    fn format(&self) -> Format;

    /// `SetFormat` with the format it has: a file may change it on the way, but from now on the
    /// samples do not.
    fn keep_format(&mut self) {}

    /// `FillBuffer`: writes the next samples to the start of `samples` and returns how many.
    /// Fewer than there is room for are the last ones before the end.
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken>;

    /// `Seek(0)`: back to the start, or to where the loop of the file begins.
    fn rewind(&mut self);

    fn is_finished(&self) -> bool;

    /// The position: `GetTicks`
    fn ticks(&self) -> i32;
}

/// A sound with its volume, which can start again at its end
pub struct Decoder {
    kind: Kind,
    source: AnySource,
    is_looping: bool,
    loop_count: i32,
}

enum AnySource {
    File(Box<dyn Source>, Volume),
    /// It does volume, balance, fades and pitch with messages to its instruments.
    Midi(Box<midi::Player>),
}

impl Decoder {
    /// `Create` and `Open`. `synth` makes the instruments for a MIDI file.
    ///
    /// Tracker modules are missing (M6), and WMA the original does not play either.
    pub fn open(mut file: Stream, synth: impl FnOnce() -> Box<dyn Synth>) -> Option<Self> {
        let mut start = [0; 33];
        let size = read_start(&mut file, &mut start)?;
        file.seek(SeekFrom::Start(0)).ok()?;
        let start = &start[..size];
        let (kind, source): (_, Box<dyn Source>) = match start.get(..4)? {
            b"MThd" => {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).ok()?;
                let player = midi::Player::open(&bytes, synth())?;
                return Some(Self::new(Kind::Midi, AnySource::Midi(Box::new(player))));
            }
            b"OggS" => match start {
                _ if start.get(28..32) == Some(b"Opus") => {
                    (Kind::Opus, Box::new(opus::Opus::open(file)?))
                }
                _ if start.get(29..33) == Some(b"vorb") => {
                    (Kind::Ogg, Box::new(vorbis::Vorbis::open(file)?))
                }
                _ => return None,
            },
            b"RIFF" => (Kind::Wav, Box::new(wav::Wav::open(file)?)),
            b"FORM" | b"fLaC" | b"\x30\x26\xb2\x75" => return None,
            _ => (Kind::Mp3, Box::new(mp3::Mp3::open(file)?)),
        };
        Some(Self::of_source(kind, source))
    }

    pub fn of_source(kind: Kind, source: Box<dyn Source>) -> Self {
        Self::new(kind, AnySource::File(source, Volume::default()))
    }

    fn new(kind: Kind, source: AnySource) -> Self {
        Self {
            kind,
            source,
            is_looping: false,
            loop_count: 0,
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn format(&self) -> Format {
        match &self.source {
            AnySource::File(source, _) => source.format(),
            AnySource::Midi(_) => midi::FORMAT,
        }
    }

    pub fn keep_format(&mut self) {
        if let AnySource::File(source, _) = &mut self.source {
            source.keep_format();
        }
    }

    /// `Decode`: fills all of `samples`, with silence after the end. Returns how many belong to
    /// the sound. With a loop that is less only for a file without any samples.
    pub fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        const MOST_LOOPS: i32 = 10;
        let mut position = 0;
        let mut depth = 0;
        loop {
            let rest = &mut samples[position..];
            let read = match &mut self.source {
                AnySource::File(source, _) => source.read(rest),
                AnySource::Midi(player) => Ok(player.read(rest)),
            };
            let Ok(read) = read else {
                rest.fill(0);
                // What came before the end is still heard, even if that is nothing
                return if depth > 0 { Ok(position) } else { Err(Broken) };
            };
            rest[read..].fill(0);
            let is_full = read == rest.len();
            position += read;
            if self.is_finished() && self.is_looping && depth < MOST_LOOPS {
                self.loop_count = self.loop_count.saturating_add(1);
                self.rewind();
                depth += 1;
                if !is_full {
                    continue;
                }
            } else if depth == MOST_LOOPS && self.loop_count < 50 {
                output::debug(format_args!(
                    "Audio Decoder: Recursion depth exceeded. Probably stream error."
                ));
            }
            return Ok(position);
        }
    }

    /// `DecodeAll`. After the last whole step one of silence follows, as in the original; it
    /// counts for the loudness of all sounds together.
    pub fn read_all(&mut self) -> Vec<i16> {
        const STEP: usize = 4096;
        // The original leaves the speed of MIDI at 1 percent here and fills the memory
        self.set_pitch(100);
        let mut samples = vec![0; STEP];
        while !self.is_finished() {
            let start = samples.len() - STEP;
            let read = self.read(&mut samples[start..]).unwrap_or(0);
            samples.truncate(start + read);
            if read < STEP {
                break;
            }
            samples.resize(start + 2 * STEP, 0);
        }
        samples
    }

    pub fn rewind(&mut self) {
        match &mut self.source {
            AnySource::File(source, _) => source.rewind(),
            AnySource::Midi(player) => player.rewind(),
        }
    }

    pub fn is_finished(&self) -> bool {
        match &self.source {
            AnySource::File(source, _) => source.is_finished(),
            AnySource::Midi(player) => player.is_finished(),
        }
    }

    pub fn set_looping(&mut self, is_looping: bool) {
        self.is_looping = is_looping;
    }

    /// How often it began again
    pub fn loop_count(&self) -> i32 {
        self.loop_count
    }

    pub fn ticks(&self) -> i32 {
        match &self.source {
            AnySource::File(source, _) => source.ticks(),
            AnySource::Midi(player) => player.ticks(),
        }
    }

    /// For the mixer. MIDI has its volume already.
    pub fn volume(&self) -> Stereo {
        match &self.source {
            AnySource::File(_, volume) => volume.heard(),
            AnySource::Midi(_) => Stereo {
                left: 100.0,
                right: 100.0,
            },
        }
    }

    pub fn set_volume(&mut self, volume: i32) {
        match &mut self.source {
            AnySource::File(_, own) => own.set(volume),
            AnySource::Midi(player) => player.set_volume(volume),
        }
    }

    pub fn fade(&mut self, end: i32, milliseconds: i32) {
        match &mut self.source {
            AnySource::File(_, volume) => volume.fade(end, milliseconds),
            AnySource::Midi(player) => player.fade(end, milliseconds),
        }
    }

    pub fn set_balance(&mut self, balance: i32) {
        match &mut self.source {
            AnySource::File(_, volume) => volume.set_balance(balance),
            AnySource::Midi(player) => player.set_balance(balance),
        }
    }

    /// `Update`, for the fades: some microseconds have passed.
    pub fn update(&mut self, microseconds: i64) {
        match &mut self.source {
            AnySource::File(_, volume) => volume.update(microseconds),
            AnySource::Midi(player) => player.update(),
        }
    }

    /// Percent. False if the decoder cannot do it, then the resampler does.
    pub fn set_pitch(&mut self, pitch: i32) -> bool {
        match &mut self.source {
            AnySource::File(..) => false,
            AnySource::Midi(player) => {
                player.set_pitch(pitch);
                true
            }
        }
    }
}

fn read_start(file: &mut Stream, start: &mut [u8]) -> Option<usize> {
    let mut size = 0;
    while size < start.len() {
        match file.read(&mut start[size..]).ok()? {
            0 => break,
            count => size += count,
        }
    }
    Some(size)
}
