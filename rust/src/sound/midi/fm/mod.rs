//! The instruments of FmMidi, which need no file: `src/midisynth.cpp`, `src/decoder_fmmidi.cpp`.
//!
//! This module and its submodules are a port of the MIDI software synthesizer by yuno
//! (`midisynth.cpp` and `midisynth.h`, as they are part of EasyRPG Player), under this license:
//!
//! Copyright (c) 2003-2006 yuno
//! All rights reserved.
//!
//! Redistribution and use in source and binary forms, with or without modification, are permitted
//! provided that the following conditions are met:
//! 1. Redistributions of source code must retain the above copyright notice, this list of
//!    conditions and the following disclaimer.
//! 2. Redistributions in binary form must reproduce the above copyright notice, this list of
//!    conditions and the following disclaimer in the documentation and/or other materials provided
//!    with the distribution.
//! 3. Neither the name of copyright holders nor the names of its contributors may be used to
//!    endorse or promote products derived from this software without specific prior written
//!    permission.
//!
//! THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS ''AS IS'' AND ANY EXPRESS
//! OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL
//! COPYRIGHT HOLDERS OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
//! EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
//! GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
//! ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
//! NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED
//! OF THE POSSIBILITY OF SUCH DAMAGE.
//!
//! The arithmetic is that of the original, with the same types in the same order, so that the
//! samples are the same ones.

mod channel;
mod operator;
mod programs;
mod tables;
mod tone;
mod voice;

use std::sync::LazyLock;

use self::channel::{Channel, DRUM_BANK, MELODY_BANK};
use self::tables::{TABLES, power};
use super::{FORMAT, Synth};

/// Which standard a sysex message has asked for
#[derive(Clone, Copy, PartialEq, Eq)]
enum SystemMode {
    Default,
    Gm,
    Gm2,
    Gs,
    Xg,
}

/// `main_volume`, which nothing changes
const MAIN_VOLUME: i32 = 8192;

/// How long after an "active sensing" message the next one has to come, in seconds
const SENSING_TIME: f32 = 0.33;

/// `FmMidiDecoder` with its `midisynth::synthesizer`
pub struct FmSynth {
    channels: [Channel; 16],
    /// Seconds until everything is silenced, `None` without "active sensing" messages
    sensing_time_left: Option<f32>,
    master_volume: i32,
    master_balance: i32,
    master_fine_tuning: i32,
    master_coarse_tuning: i32,
    master_frequency_multiplier: f32,
    /// The sum of the notes before the limit, kept to not allocate it again
    mix: Vec<i32>,
}

impl FmSynth {
    #[expect(
        clippy::new_without_default,
        reason = "it computes the tables, which is no default"
    )]
    pub fn new() -> Self {
        // Now and not with the first note, which the thread of the sound plays
        LazyLock::force(&TABLES);
        Self {
            channels: std::array::from_fn(|i| {
                Channel::new(if i == 9 { DRUM_BANK } else { MELODY_BANK })
            }),
            sensing_time_left: None,
            master_volume: 16383,
            master_balance: 8192,
            master_fine_tuning: 8192,
            master_coarse_tuning: 8192,
            master_frequency_multiplier: 1.0,
            mix: Vec::new(),
        }
    }

    /// The notes go on.
    fn reset_all_parameters(&mut self) {
        self.sensing_time_left = None;
        self.master_volume = 16383;
        self.master_balance = 8192;
        self.master_fine_tuning = 8192;
        self.master_coarse_tuning = 8192;
        self.master_frequency_multiplier = 1.0;
        self.channels
            .iter_mut()
            .for_each(Channel::reset_all_parameters);
    }

    fn all_sound_off(&mut self) {
        self.channels.iter_mut().for_each(Channel::all_sound_off);
    }

    fn set_system_mode(&mut self, mode: SystemMode) {
        self.all_sound_off();
        self.reset_all_parameters();
        for channel in &mut self.channels {
            channel.set_system_mode(mode);
        }
    }

    fn update_master_frequency_multiplier(&mut self) {
        let octaves = f64::from(self.master_coarse_tuning - 8192) / (128.0 * 100.0 * 12.0)
            + f64::from(self.master_fine_tuning - 8192) / (8192.0 * 100.0 * 12.0);
        let value = power(2.0, octaves) as f32;
        if self.master_frequency_multiplier != value {
            self.master_frequency_multiplier = value;
            for channel in &mut self.channels {
                channel.set_master_frequency_multiplier(value);
            }
        }
    }

    /// `synthesize_mixing`: the time of "active sensing" passes.
    fn pass_sensing_time(&mut self, seconds: f32) {
        match self.sensing_time_left {
            Some(0.0) => {
                self.all_sound_off();
                self.sensing_time_left = None;
            }
            Some(left) => self.sensing_time_left = Some((left - seconds).max(0.0)),
            None => {}
        }
    }
}

impl Synth for FmSynth {
    /// `midi_event`
    fn message(&mut self, message: u32) {
        let [status, first, second, _] = message.to_le_bytes();
        let (first, second) = (first & 0x7f, second & 0x7f);
        match status {
            0xfe => self.sensing_time_left = Some(SENSING_TIME),
            0xff => {
                self.all_sound_off();
                self.reset_all_parameters();
            }
            _ => {
                let channel = &mut self.channels[usize::from(status & 0x0f)];
                match status & 0xf0 {
                    0x80 => channel.note_off(first),
                    0x90 => channel.note_on(first, second),
                    0xa0 => channel.polyphonic_key_pressure(first, second),
                    0xb0 => channel.control_change(first, second),
                    0xc0 => channel.program_change(first),
                    0xd0 => channel.channel_pressure(first),
                    0xe0 => channel.pitch_bend((i32::from(second) << 7) | i32::from(first)),
                    _ => {}
                }
            }
        }
    }

    /// `sysex_message`: only whole messages of these forms do something.
    fn sysex(&mut self, message: &[u8]) {
        /// Two data bytes of 7 bits, the low one first
        fn number(low: u8, high: u8) -> i32 {
            i32::from(low & 0x7f) | (i32::from(high & 0x7f) << 7)
        }
        match *message {
            [0xf0, 0x7e, 0x7f, 0x09, 0x01, 0xf7] => self.set_system_mode(SystemMode::Gm),
            // "GM off" and "GM2 on"
            [0xf0, 0x7e, 0x7f, 0x09, 0x02 | 0x03, 0xf7] => self.set_system_mode(SystemMode::Gm2),
            [
                0xf0,
                0x41,
                _,
                0x42,
                0x12,
                0x40,
                0x00,
                0x7f,
                0x00,
                0x41,
                0xf7,
            ] => {
                self.set_system_mode(SystemMode::Gs);
            }
            [0xf0, 0x43, 0x10..=0x1f, 0x4c, 0x00, 0x00, 0x7e, 0x00, 0xf7] => {
                self.set_system_mode(SystemMode::Xg);
            }
            [0xf0, 0x7f, 0x7f, 0x04, kind @ 0x01..=0x04, low, high, 0xf7] => {
                let value = number(low, high);
                match kind {
                    0x01 => self.master_volume = value,
                    0x02 => self.master_balance = value,
                    0x03 => {
                        self.master_fine_tuning = value;
                        self.update_master_frequency_multiplier();
                    }
                    _ => {
                        self.master_coarse_tuning = value;
                        self.update_master_frequency_multiplier();
                    }
                }
            }
            // Use a channel for drums
            [
                0xf0,
                0x41,
                0x10..=0x1f,
                0x42,
                0x12,
                0x40,
                part @ 0x10..=0x1f,
                0x15,
                map,
                _,
                0xf7,
            ] => {
                self.channels[usize::from(part & 0x0f)].set_rhythm_part(map != 0);
            }
            _ => {}
        }
    }

    /// `synthesizer::synthesize`
    fn read(&mut self, samples: &mut [i16]) {
        let rate = FORMAT.rate as f32;
        let frames = samples.len() / 2;
        self.pass_sensing_time(frames as f32 / rate);
        self.mix.clear();
        self.mix.resize(frames * 2, 0);
        let volume = MAIN_VOLUME * self.master_volume / 16384;
        for channel in &mut self.channels {
            channel.add_to(&mut self.mix, rate, volume, self.master_balance);
        }
        let (whole, rest) = samples.split_at_mut(frames * 2);
        for (sample, &sum) in whole.iter_mut().zip(&self.mix) {
            *sample = sum.clamp(-32767, 32767) as i16;
        }
        rest.fill(0);
    }
}
