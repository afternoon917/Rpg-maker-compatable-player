//! One of the 16 MIDI channels: its controllers and its notes.
//!
//! From the FM MIDI synthesizer by yuno (`midisynth.cpp`, 2003-2006, BSD 3-clause, the license is
//! in [`super`]) as it is part of EasyRPG Player.

use std::f64::consts::PI;

use super::SystemMode;
use super::programs::{DRUMS, OTHER_DRUM, PROGRAMS};
use super::tables::power;
use super::voice::Voice;

/// The bank of the drums, and what a melodic channel starts with
pub(super) const DRUM_BANK: i32 = 0x3c00;
pub(super) const MELODY_BANK: i32 = 0x3c80;

/// Of the two low frequency oscillators that controllers start, in Hertz
const TREMOLO_FREQUENCY: f32 = 3.0;
const VIBRATO_FREQUENCY: f32 = 3.0;

/// The largest value of 14 bits
const MOST: i32 = 0x3fff;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    On,
    Released,
    Silenced,
}

struct Note {
    voice: Voice,
    key: u8,
    status: Status,
    /// A new drum silences those of its group. 0 is no group.
    group: u8,
    /// Of the drum, 0 to 16383
    panpot: i32,
}

/// The original has no limit. A song that never lifts the pedal gets slower and slower there.
const MAX_NOTES: usize = 128;

pub(super) struct Channel {
    /// In the order in which they began, which is the order in which they are added up
    notes: Vec<Note>,
    default_bank: i32,
    /// `128 * bank + number`
    program: i32,
    bank: i32,
    panpot: i32,
    volume: i32,
    expression: i32,
    pressure: i32,
    pitch_bend: i32,
    pitch_bend_sensitivity: i32,
    modulation_depth: i32,
    modulation_depth_range: i32,
    damper: i32,
    freeze: i32,
    fine_tuning: i32,
    coarse_tuning: i32,
    /// The parameter that the data entry controllers change, [`MOST`] if none
    rpn: i32,
    nrpn: i32,
    mono: bool,
    frequency_multiplier: f32,
    master_frequency_multiplier: f32,
    system_mode: SystemMode,
}

impl Channel {
    pub fn new(default_bank: i32) -> Self {
        let mut channel = Self {
            notes: Vec::with_capacity(16),
            default_bank,
            program: 0,
            bank: 0,
            panpot: 0,
            volume: 0,
            expression: 0,
            pressure: 0,
            pitch_bend: 0,
            pitch_bend_sensitivity: 0,
            modulation_depth: 0,
            modulation_depth_range: 0,
            damper: 0,
            freeze: 0,
            fine_tuning: 0,
            coarse_tuning: 0,
            rpn: MOST,
            nrpn: MOST,
            mono: false,
            frequency_multiplier: 0.0,
            master_frequency_multiplier: 1.0,
            system_mode: SystemMode::Default,
        };
        channel.reset_all_parameters();
        channel
    }

    /// Adds the notes to `mix` and drops those that have ended. Returns how many there were.
    pub fn add_to(
        &mut self,
        mix: &mut [i32],
        rate: f32,
        master_volume: i32,
        master_balance: i32,
    ) -> usize {
        let count = self.notes.len();
        if count == 0 {
            return 0;
        }
        let level = f64::from(master_volume) * f64::from(self.volume) * f64::from(self.expression)
            / (16383.0 * 16383.0 * 16383.0);
        let volume = level * level * 16383.0;
        let channel_panpot = self.panpot;
        self.notes.retain_mut(|note| {
            let panpot = pan(pan(note.panpot, channel_panpot), master_balance);
            let angle = f64::from((panpot - 1).max(0)) * (PI / 2.0 / 16382.0);
            let left = (volume * angle.cos()) as i32;
            let right = (volume * angle.sin()) as i32;
            note.voice.add_to(mix, rate, left, right)
        });
        count
    }

    pub fn reset_all_parameters(&mut self) {
        self.program = self.default_bank * 128;
        self.bank = self.default_bank;
        self.panpot = 8192;
        self.volume = 12800;
        self.fine_tuning = 8192;
        self.coarse_tuning = 8192;
        self.master_frequency_multiplier = 1.0;
        self.mono = false;
        self.system_mode = SystemMode::Default;
        self.reset_all_controllers();
    }

    /// As in the original, damper, freeze and pressure do not reach the notes that sound: their
    /// values are set to 0 before they are compared with 0.
    fn reset_all_controllers(&mut self) {
        self.expression = MOST;
        self.pressure = 0;
        self.pitch_bend = 8192;
        self.pitch_bend_sensitivity = 256;
        self.frequency_multiplier = 0.0;
        self.update_frequency_multiplier();
        self.modulation_depth = 0;
        self.modulation_depth_range = 64;
        self.update_modulation();
        self.damper = 0;
        self.set_sostenuto(0);
        self.freeze = 0;
        self.rpn = MOST;
        self.nrpn = MOST;
    }

    fn voices(&mut self) -> impl Iterator<Item = &mut Voice> {
        self.notes.iter_mut().map(|note| &mut note.voice)
    }

    /// The notes whose key is still pressed
    fn pressed(&mut self) -> impl Iterator<Item = &mut Note> {
        let notes = self.notes.iter_mut();
        notes.filter(|note| note.status == Status::On)
    }

    fn all_notes_off(&mut self) {
        for note in self.pressed() {
            note.status = Status::Released;
            note.voice.key_off();
        }
    }

    pub fn all_sound_off(&mut self) {
        for note in &mut self.notes {
            if note.status != Status::Silenced {
                note.status = Status::Silenced;
                note.voice.sound_off();
            }
        }
    }

    /// A velocity of 0 releases the key.
    pub fn note_on(&mut self, key: u8, velocity: u8) {
        self.note_off(key);
        if velocity == 0 {
            return;
        }
        if self.mono {
            self.all_sound_off();
        }
        // `fm_note_factory::note_on`. Every program of 0 to 127 exists, and the drums of other
        // sets than the first are those of the first, so the bank only says whether these are
        // drums.
        let (mut voice, group, panpot) = if self.program >> 14 == DRUM_BANK >> 7 {
            let drum = DRUMS.iter().find(|(drum_key, _)| *drum_key == key);
            let drum = drum.map_or(&OTHER_DRUM, |(_, drum)| drum);
            let voice = Voice::new(&drum.tone, drum.key, velocity, 1.0);
            (voice, drum.group, i32::from(drum.panpot))
        } else {
            let tone = &PROGRAMS[(self.program & 127) as usize];
            let voice = Voice::new(tone, key, velocity, self.frequency_multiplier);
            (voice, 0, 8192)
        };
        if group != 0 {
            for note in self.notes.iter_mut().filter(|note| note.group == group) {
                note.voice.sound_off();
            }
        }
        if self.freeze != 0 {
            voice.set_freeze(self.freeze);
        }
        if self.damper != 0 {
            voice.set_damper(self.damper);
        }
        if self.modulation_depth != 0 {
            voice.set_vibrato(self.vibrato_depth(), VIBRATO_FREQUENCY);
        }
        if self.pressure != 0 {
            voice.set_tremolo(self.pressure, TREMOLO_FREQUENCY);
        }
        if self.notes.len() >= MAX_NOTES {
            // One that only the pedal holds, and the oldest one is the softest
            let released = self.notes.iter().position(|note| note.status != Status::On);
            self.notes.remove(released.unwrap_or(0));
        }
        self.notes.push(Note {
            voice,
            key,
            status: Status::On,
            group,
            panpot,
        });
    }

    pub fn note_off(&mut self, key: u8) {
        for note in self.pressed().filter(|note| note.key == key) {
            note.status = Status::Released;
            note.voice.key_off();
        }
    }

    pub fn polyphonic_key_pressure(&mut self, key: u8, value: u8) {
        for note in self.pressed().filter(|note| note.key == key) {
            note.voice.set_tremolo(i32::from(value), TREMOLO_FREQUENCY);
        }
    }

    pub fn program_change(&mut self, number: u8) {
        self.program = 128 * self.bank + i32::from(number);
    }

    pub fn channel_pressure(&mut self, value: u8) {
        let value = i32::from(value);
        if self.pressure != value {
            self.pressure = value;
            for note in self.pressed() {
                note.voice.set_tremolo(value, TREMOLO_FREQUENCY);
            }
        }
    }

    /// 14 bits
    pub fn pitch_bend(&mut self, value: i32) {
        self.pitch_bend = value;
        self.update_frequency_multiplier();
    }

    /// `value` is 7 bits. As in the original, the controllers 0x00 and 0x20, 0x07 and 0x27 and so
    /// on are the high and the low half of a number, except that both bank selects set the high
    /// half.
    pub fn control_change(&mut self, control: u8, value: u8) {
        let value = i32::from(value);
        let high = |old: i32| (old & 0x7f) | (value << 7);
        let low = |old: i32| (old & !0x7f) | value;
        match control {
            0x00 | 0x20 => self.bank_select(high(self.bank)),
            0x01 => self.set_modulation_depth(high(self.modulation_depth)),
            0x21 => self.set_modulation_depth(low(self.modulation_depth)),
            0x06 => self.set_registered_parameter(high(self.registered_parameter())),
            0x26 => self.set_registered_parameter(low(self.registered_parameter())),
            0x07 => self.volume = high(self.volume),
            0x27 => self.volume = low(self.volume),
            0x0a => self.panpot = high(self.panpot),
            0x2a => self.panpot = low(self.panpot),
            0x0b => self.expression = high(self.expression),
            0x2b => self.expression = low(self.expression),
            0x40 => self.set_damper(value),
            0x42 => self.set_sostenuto(value),
            0x45 => self.set_freeze(value),
            0x60 => self.set_registered_parameter(MOST.min(self.registered_parameter() + 1)),
            0x61 => self.set_registered_parameter(0.max(self.registered_parameter() - 1)),
            0x62 => (self.nrpn, self.rpn) = (low(self.nrpn), MOST),
            0x63 => (self.nrpn, self.rpn) = (high(self.nrpn), MOST),
            0x64 => (self.rpn, self.nrpn) = (low(self.rpn), MOST),
            0x65 => (self.rpn, self.nrpn) = (high(self.rpn), MOST),
            0x78 => self.all_sound_off(),
            0x79 => self.reset_all_controllers(),
            0x7b..=0x7d => self.all_notes_off(),
            0x7e => {
                self.all_notes_off();
                self.mono = true;
            }
            0x7f => {
                self.all_notes_off();
                self.mono = false;
            }
            _ => {}
        }
    }

    fn bank_select(&mut self, value: i32) {
        let drums = DRUM_BANK | (value & 0x7f);
        let keeps_drums = self.default_bank == DRUM_BANK;
        match self.system_mode {
            SystemMode::Gm => {}
            SystemMode::Gs => {
                if (self.bank & 0x3f80 == DRUM_BANK) == (value & 0x3f80 == DRUM_BANK) {
                    self.bank = value;
                }
            }
            SystemMode::Xg if keeps_drums || value & 0x3f80 == 0x3f80 => self.bank = drums,
            SystemMode::Default | SystemMode::Gm2 if keeps_drums => self.bank = drums,
            SystemMode::Xg | SystemMode::Default | SystemMode::Gm2 => self.bank = value,
        }
    }

    /// The sysex message "use for rhythm part"
    pub fn set_rhythm_part(&mut self, is_rhythm: bool) {
        self.bank = if is_rhythm { DRUM_BANK } else { MELODY_BANK };
        self.program_change(0);
    }

    pub fn set_system_mode(&mut self, mode: SystemMode) {
        self.system_mode = mode;
    }

    pub fn set_master_frequency_multiplier(&mut self, multiplier: f32) {
        self.master_frequency_multiplier = multiplier;
        self.update_frequency_multiplier();
    }

    fn set_damper(&mut self, value: i32) {
        if self.damper != value {
            self.damper = value;
            self.voices().for_each(|voice| voice.set_damper(value));
        }
    }

    fn set_sostenuto(&mut self, value: i32) {
        self.voices().for_each(|voice| voice.set_sostenuto(value));
    }

    fn set_freeze(&mut self, value: i32) {
        if self.freeze != value {
            self.freeze = value;
            self.voices().for_each(|voice| voice.set_freeze(value));
        }
    }

    fn set_modulation_depth(&mut self, value: i32) {
        self.modulation_depth = value;
        self.update_modulation();
    }

    fn registered_parameter(&self) -> i32 {
        match self.rpn {
            0 => self.pitch_bend_sensitivity,
            1 => self.fine_tuning,
            2 => self.coarse_tuning,
            5 => self.modulation_depth_range,
            _ => 0,
        }
    }

    fn set_registered_parameter(&mut self, value: i32) {
        match self.rpn {
            0 => {
                self.pitch_bend_sensitivity = value;
                self.update_frequency_multiplier();
            }
            1 => {
                self.fine_tuning = value;
                self.update_frequency_multiplier();
            }
            2 => {
                self.coarse_tuning = value;
                self.update_frequency_multiplier();
            }
            5 => {
                self.modulation_depth_range = value;
                self.update_modulation();
            }
            _ => {}
        }
    }

    fn update_frequency_multiplier(&mut self) {
        let octaves = f64::from(self.coarse_tuning - 8192) / (128.0 * 100.0 * 12.0)
            + f64::from(self.fine_tuning - 8192) / (8192.0 * 100.0 * 12.0)
            + f64::from(self.pitch_bend - 8192) * f64::from(self.pitch_bend_sensitivity)
                / (8192.0 * 128.0 * 12.0);
        let value = (f64::from(self.master_frequency_multiplier) * power(2.0, octaves)) as f32;
        if self.frequency_multiplier != value {
            self.frequency_multiplier = value;
            self.voices()
                .for_each(|voice| voice.set_frequency_multiplier(value));
        }
    }

    /// In semitones
    fn vibrato_depth(&self) -> f32 {
        (f64::from(self.modulation_depth) * f64::from(self.modulation_depth_range)
            / (16383.0 * 128.0)) as f32
    }

    fn update_modulation(&mut self) {
        let depth = self.vibrato_depth();
        self.voices()
            .for_each(|voice| voice.set_vibrato(depth, VIBRATO_FREQUENCY));
    }
}

/// Moves a panpot (0 to 16383, the middle 8192) towards the side of another one
fn pan(panpot: i32, towards: i32) -> i32 {
    if towards <= 8192 {
        panpot * towards / 8192
    } else {
        panpot * (16384 - towards) / 8192 + (towards - 8192) * 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ended_notes_are_dropped_and_the_others_keep_their_order() {
        let mut channel = Channel::new(MELODY_BANK);
        for key in [60, 62, 64] {
            channel.note_on(key, 100);
        }
        channel.control_change(0x78, 0);
        channel.note_on(65, 100);
        let mut mix = vec![0; 2 * 4410];
        assert_eq!(channel.add_to(&mut mix, 44100.0, 8191, 8192), 4);
        channel.note_on(67, 100);
        let keys: Vec<u8> = channel.notes.iter().map(|note| note.key).collect();
        assert_eq!(keys, [65, 67]);
    }

    #[test]
    fn a_drum_silences_its_group() {
        let mut channel = Channel::new(DRUM_BANK);
        channel.note_on(81, 100);
        channel.note_on(80, 100);
        let mut mix = vec![0; 2 * 4410];
        channel.add_to(&mut mix, 44100.0, 8191, 8192);
        let keys: Vec<u8> = channel.notes.iter().map(|note| note.key).collect();
        assert_eq!(keys, [80]);
    }
}
