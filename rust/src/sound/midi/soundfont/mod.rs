//! Instruments from a soundfont (`.sf2`): `src/decoder_fluidsynth.cpp` with FluidSynth, a
//! synthesizer by Peter Hanappe and others.
//!
//! A soundfont has presets, which are the programs of MIDI. A preset has zones of instruments,
//! and an instrument has zones of samples, all of them for some keys and velocities. A zone
//! sets [`generator`]s, which are the parameters of a voice, and [`modulator`]s, which let
//! controllers change them. The [`synth`] starts a [`voice`] for each zone that has the key.
//! The [`tone`] of a voice makes the sound, and the [`mixer`] adds all of them.

mod channel;
mod control;
mod conversions;
mod dither;
mod envelope;
mod file;
mod filter;
mod generator;
mod mixer;
mod modulator;
mod preset;
mod random;
mod synth;
mod sysex;
mod tables;
mod tone;
mod tuning;
mod voice;
mod wave;

use std::sync::Arc;

use self::file::FontFile;
use self::preset::Instruments;
use self::synth::Synthesizer;
use self::sysex::Command;
use self::wave::Waveforms;
use super::Synth;
use crate::files::Stream;

/// Frames in a second
const RATE: f64 = 44100.0;
/// Frames in a block: envelopes and oscillators have a new value for each one
/// (`FLUID_BUFSIZE`).
const BLOCK: usize = 64;

/// A soundfont in memory. Reading one can take a second, so all players share it.
#[derive(Debug)]
pub struct SoundFont {
    waveforms: Waveforms,
    instruments: Instruments,
}

impl SoundFont {
    /// `None` if the file is no soundfont.
    pub fn read(file: Stream) -> Option<Self> {
        let file = FontFile::read(file)?;
        // `fluid_sffile_read_wav`
        if file.waveforms.values.is_empty() {
            return None;
        }
        let instruments = Instruments::new(&file)?;
        Some(Self {
            waveforms: file.waveforms,
            instruments,
        })
    }
}

/// A FluidSynth with the options of the original: 44100 frames in a second, gain 0.6, 256
/// voices, no reverb and no chorus. The original also asks for linear interpolation, but the
/// reset message at the start of each song brings back the better one of FluidSynth.
pub struct SoundFontSynth {
    synth: Synthesizer,
}

impl SoundFontSynth {
    pub fn new(font: Arc<SoundFont>) -> Self {
        let synth = Synthesizer::new(font, 0);
        Self { synth }
    }

    /// One that is chosen while the game runs. To find out if it can play at all, the original
    /// has already made a block.
    pub fn new_checked(font: Arc<SoundFont>) -> Self {
        let synth = Synthesizer::new(font, BLOCK);
        Self { synth }
    }
}

impl Synth for SoundFontSynth {
    /// `FluidSynthDecoder::SendMidiMessage`
    fn message(&mut self, message: u32) {
        let [status, first, second, _] = message.to_le_bytes();
        let channel = usize::from(status & 15);
        let (first, second) = (first & 127, second & 127);
        let synth = &mut self.synth;
        synth.begin_message();
        match status >> 4 {
            0x8 => synth.release_key(channel, first),
            0x9 => synth.press_key(channel, first, second),
            0xA => synth.set_key_pressure(channel, first, second),
            0xB => synth.change_controller(channel, first, second),
            0xC => synth.change_program(channel, first),
            0xD => synth.set_pressure(channel, first),
            0xE => synth.bend_pitch(channel, u16::from(second) << 7 | u16::from(first)),
            _ => {}
        }
    }

    /// `FluidSynthDecoder::SendSysExMessage`
    fn sysex(&mut self, message: &[u8]) {
        if let [_, data @ .., _] = message
            && let Some(command) = Command::parse(data)
        {
            self.synth.begin_message();
            self.synth.run(command);
        }
    }

    /// `FluidSynthDecoder::FillBuffer`
    fn read(&mut self, samples: &mut [i16]) {
        self.synth.read(samples);
    }

    fn needs_soft_reset(&self) -> bool {
        true
    }
}
