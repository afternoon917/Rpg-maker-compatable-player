//! Music and sounds: from a file to the samples for the loudspeaker.
//!
//! Nothing here knows the game or the system. [`speaker::Speaker`] is shared by two threads: the
//! game starts and changes sounds, and the system asks for the next samples. All samples are
//! `i16`, as everything of the original is that Android uses.
//!
//! ```text
//! Stream -> Source (WAV, OGG, MP3) or midi::Player -> Decoder -> Resampler -> Mixer
//!           samples as in the file                    volume,    rate and     one sum,
//!                                                     loop       pitch        with a limit
//! ```

pub mod cache;
pub mod decoder;
pub mod midi;
pub mod mixer;
mod module;
pub mod mp3;
pub mod ogg;
pub mod opus;
pub mod resampler;
pub mod speaker;
pub mod speex;
pub mod volume;
pub mod vorbis;
pub mod wav;

/// The samples of a decoder. Those of the channels take turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Frames in a second. A frame has one sample for each channel.
    pub rate: u32,
    pub channels: usize,
}

/// `GetType`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wav,
    Ogg,
    Opus,
    Mp3,
    Midi,
    /// MOD, XM, S3M and IT
    Module,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Wav => "wav",
            Kind::Ogg => "ogg",
            Kind::Opus => "opus",
            Kind::Mp3 => "mp3",
            Kind::Midi => "midi",
            Kind::Module => "mod",
        }
    }
}

/// A decoder cannot go on. Its sound ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken;
